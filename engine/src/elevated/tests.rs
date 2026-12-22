//! The allow-list, the request and the helper, with hostile inputs. The password prompt
//! itself can't run here: a fake [`Elevator`] runs the helper in this process instead.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};

use super::allow::{Action, AllowList, Place, Refusal};
use super::helper::{self, Host, ServiceStop};
use super::request::{self, Outcome, Request, parse_request};
use super::*;
use crate::model::{Rule, RuleKind};
use crate::sweep::Sweep;

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("admin-cleanup-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    // The Mac's temporary folder sits under a link (/var is /private/var), which the
    // allow-list refuses; the real path has none.
    #[cfg(unix)]
    let dir = fs::canonicalize(&dir).unwrap();
    dir
}

fn text(p: &Path) -> String {
    p.to_str().unwrap().to_string()
}

fn swept(path: &Path) -> Place {
    Place {
        path: path.to_path_buf(),
        action: Action::Sweep(Sweep::new(0)),
    }
}

/// A place with one old file inside, and the list that allows only it.
fn one_place(root: &Path) -> (PathBuf, AllowList) {
    let place = root.join("system/cache");
    fs::create_dir_all(&place).unwrap();
    fs::write(place.join("old.bin"), vec![1u8; 9000]).unwrap();
    let list = AllowList::new(vec![swept(&place)]);
    (place, list)
}

#[cfg(unix)]
fn me() -> Option<u32> {
    // SAFETY: getuid has no preconditions.
    Some(unsafe { libc::getuid() })
}

#[cfg(not(unix))]
fn me() -> Option<u32> {
    None
}

#[derive(Default)]
struct FakeHost {
    tools: Vec<&'static str>,
    tool_ok: bool,
    ran: RefCell<Vec<String>>,
    stop: Option<ServiceStop>,
    started: Cell<bool>,
}

impl Host for FakeHost {
    fn find_tool(&self, name: &str) -> Option<PathBuf> {
        self.tools
            .contains(&name)
            .then(|| PathBuf::from("/usr/bin").join(name))
    }

    fn run_tool(&self, tool: &Path, args: &[&str]) -> bool {
        self.ran
            .borrow_mut()
            .push(format!("{} {}", fsutil_name(tool), args.join(" ")));
        self.tool_ok
    }

    fn stop_update_service(&self) -> ServiceStop {
        self.stop.unwrap_or(ServiceStop::Busy)
    }

    fn start_update_service(&self) {
        self.started.set(true);
    }
}

fn fsutil_name(p: &Path) -> String {
    crate::fsutil::file_name(p)
}

fn request_for(places: &[&str]) -> Request {
    Request::new(places.iter().map(|p| p.to_string()).collect(), vec![], None)
}

// The allow-list

#[test]
fn the_exact_place_is_accepted() {
    let root = sandbox("exact");
    let (place, list) = one_place(&root);
    assert_eq!(list.check(&text(&place)).map(|p| &p.path), Ok(&place));
    // A trailing slash names the same folder.
    assert!(list.check(&format!("{}/", text(&place))).is_ok());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn hostile_paths_are_refused() {
    let root = sandbox("hostile");
    let (place, list) = one_place(&root);
    let p = text(&place);
    let cases: Vec<(String, Refusal)> = vec![
        (String::new(), Refusal::Empty),
        ("relative/system/cache".into(), Refusal::Relative),
        ("system/cache".into(), Refusal::Relative),
        (format!("{p}/../cache"), Refusal::DotSteps),
        (format!("{p}/.."), Refusal::DotSteps),
        (format!("{p}/./"), Refusal::DotSteps),
        (format!("{}/system/./cache", text(&root)), Refusal::DotSteps),
        (format!("{p}\0"), Refusal::Nul),
        (format!("{p}/{}", "a".repeat(2000)), Refusal::TooLong),
        // Something inside the place, the folder above it, a neighbour.
        (format!("{p}/old.bin"), Refusal::NotAllowed),
        (text(&root.join("system")), Refusal::NotAllowed),
        (format!("{p}-evil"), Refusal::NotAllowed),
        (format!("{p}2"), Refusal::NotAllowed),
        (text(&std::env::temp_dir()), Refusal::NotAllowed),
    ];
    for (raw, why) in cases {
        assert_eq!(list.check(&raw).err(), Some(why), "{raw:?}");
        assert!(!list.names_a_place(&raw), "{raw:?}");
    }
    // System folders that aren't on the list, whatever this system calls them.
    for raw in [
        "/",
        "/etc",
        "/var/lib/dpkg",
        "C:\\",
        "C:\\Windows\\System32",
    ] {
        assert!(list.check(raw).is_err(), "{raw:?}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_place_that_is_a_link_or_sits_under_one_is_refused() {
    let root = sandbox("links");
    let elsewhere = root.join("elsewhere");
    fs::create_dir_all(elsewhere.join("cache")).unwrap();
    // The place itself is a link to another folder.
    let linked = root.join("linked");
    std::os::unix::fs::symlink(&elsewhere, &linked).unwrap();
    // The place sits in a folder that is a link.
    let place_under_link = linked.join("cache");
    // The place is a link to the important folder.
    let place_is_link = root.join("cache-link");
    std::os::unix::fs::symlink(elsewhere.join("cache"), &place_is_link).unwrap();
    let list = AllowList::new(vec![swept(&place_under_link), swept(&place_is_link)]);
    assert_eq!(
        list.check(&text(&place_under_link)).err(),
        Some(Refusal::Link)
    );
    assert_eq!(list.check(&text(&place_is_link)).err(), Some(Refusal::Link));
    // Text alone can't tell: the full check is what the helper runs.
    assert!(list.names_a_place(&text(&place_is_link)));
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_place_must_be_there_and_of_the_right_kind() {
    let root = sandbox("kind");
    let folder = root.join("dumps");
    let file = root.join("MEMORY.DMP");
    fs::create_dir_all(&folder).unwrap();
    fs::write(&file, b"dump").unwrap();
    let list = AllowList::new(vec![
        Place {
            path: folder.clone(),
            action: Action::File,
        },
        swept(&file),
        swept(&root.join("not-there")),
    ]);
    assert_eq!(list.check(&text(&folder)).err(), Some(Refusal::Missing));
    assert_eq!(list.check(&text(&file)).err(), Some(Refusal::Missing));
    assert_eq!(
        list.check(&text(&root.join("not-there"))).err(),
        Some(Refusal::Missing)
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_list_never_holds_the_top_of_a_disk_or_a_relative_place() {
    let root = sandbox("top");
    let top = root.ancestors().last().unwrap().to_path_buf();
    let list = AllowList::new(vec![
        swept(&top),
        swept(&top.join("var")),
        swept(Path::new("var/tmp")),
        swept(&root.join("a/b")),
    ]);
    let kept: Vec<_> = list.places().iter().map(|p| p.path.clone()).collect();
    assert_eq!(kept, vec![root.join("a/b")]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn linux_places_are_exactly_the_system_caches() {
    let places = super::allow::linux_places();
    let mut paths: Vec<_> = places.iter().map(|p| text(&p.path)).collect();
    paths.sort();
    assert_eq!(
        paths,
        [
            "/var/cache/apt/archives",
            "/var/cache/dnf",
            "/var/cache/pacman/pkg",
            "/var/log/journal",
            "/var/tmp",
        ]
    );
    for place in &places {
        match (text(&place.path).as_str(), place.action) {
            (
                "/var/log/journal",
                Action::Tool {
                    name,
                    args,
                    fallback,
                },
            ) => {
                assert_eq!(
                    (name, args, fallback),
                    ("journalctl", &["--vacuum-time=7d"][..], None)
                );
            }
            ("/var/cache/apt/archives", Action::Tool { name, fallback, .. }) => {
                assert_eq!(name, "apt-get");
                assert!(fallback.is_some_and(|s| s.keep.contains(&"partial")));
            }
            ("/var/cache/dnf", Action::Tool { name, args, .. }) => {
                assert_eq!((name, args), ("dnf", &["clean", "packages"][..]));
            }
            ("/var/cache/pacman/pkg", Action::Tool { name, args, .. }) => {
                assert_eq!((name, args), ("paccache", &["-rk2"][..]));
            }
            ("/var/tmp", Action::Sweep(s)) => assert!(s.min_age_hours >= 30 * 24),
            other => panic!("unexpected {other:?}"),
        }
    }
}

#[test]
fn every_linux_place_is_one_the_scan_lists() {
    let catalog: Vec<_> = crate::catalog::linux()
        .into_iter()
        .map(|l| l.path)
        .collect();
    for place in super::allow::linux_places() {
        assert!(
            catalog.contains(&text(&place.path).as_str()),
            "{:?}",
            place.path
        );
    }
}

#[test]
fn windows_places_are_all_inside_the_windows_folder() {
    let windows = Path::new("/win");
    let places = super::allow::windows_places(windows);
    assert_eq!(places.len(), 8);
    for place in &places {
        assert!(place.path.starts_with(windows), "{:?}", place.path);
    }
    let action = |end: &str| {
        places
            .iter()
            .find(|p| p.path.ends_with(end))
            .map(|p| p.action)
            .unwrap()
    };
    assert!(matches!(action("Download"), Action::WindowsUpdate(_)));
    assert_eq!(action("MEMORY.DMP"), Action::File);
    assert!(matches!(action("Prefetch"), Action::Sweep(s) if s.keep.contains(&"Layout.ini")));
    assert!(matches!(action("Temp"), Action::Sweep(s) if s.min_age_hours == 24));
}

// The request

#[test]
fn a_request_makes_the_round_trip() {
    let request = Request::new(
        vec!["/var/cache/apt/archives".into()],
        vec![Rule {
            kind: RuleKind::Pattern,
            value: "*.keep".into(),
            note: String::new(),
        }],
        Some("/home/me".into()),
    );
    let bytes = serde_json::to_vec(&request).unwrap();
    assert_eq!(parse_request(&bytes), Ok(request));
}

#[test]
fn hostile_requests_are_refused() {
    let many: Vec<String> = (0..17).map(|i| format!("\"/var/tmp{i}\"")).collect();
    let many = format!("{{\"version\":1,\"places\":[{}]}}", many.join(","));
    let huge = format!(
        "{{\"version\":1,\"places\":[\"{}\"]}}",
        "a".repeat(70 * 1024)
    );
    let cases: Vec<(Vec<u8>, &str)> = vec![
        (vec![], "empty"),
        (vec![0xff, 0xfe, b'{', b'}'], "not utf-8"),
        (
            b"{\"version\":1,\"places\":[\"/var/\xff\"]}".to_vec(),
            "not utf-8 path",
        ),
        (b"not json".to_vec(), "not json"),
        (b"{}".to_vec(), "no fields"),
        (b"null".to_vec(), "null"),
        (b"[\"/var/tmp\"]".to_vec(), "a list"),
        (
            b"{\"version\":2,\"places\":[\"/var/tmp\"]}".to_vec(),
            "version",
        ),
        (b"{\"version\":1,\"places\":[]}".to_vec(), "no places"),
        (b"{\"version\":1,\"places\":[1]}".to_vec(), "number"),
        (b"{\"version\":1,\"places\":[null]}".to_vec(), "null place"),
        (
            b"{\"version\":1,\"places\":\"/var/tmp\"}".to_vec(),
            "string",
        ),
        (
            b"{\"version\":1,\"places\":[\"/var/tmp\"],\"permanent\":false,\"run\":\"sh\"}"
                .to_vec(),
            "unknown field",
        ),
        (
            "\u{feff}{\"version\":1,\"places\":[\"/var/tmp\"]}"
                .as_bytes()
                .to_vec(),
            "byte order mark",
        ),
        (many.into_bytes(), "too many"),
        (huge.into_bytes(), "too big"),
    ];
    for (bytes, what) in cases {
        assert!(parse_request(&bytes).is_err(), "{what}");
    }
}

#[test]
fn a_request_in_the_apps_private_folder_is_read() {
    let root = sandbox("read-ok");
    let dir = make_private_dir(&root).unwrap();
    let file = write_request(&dir, &request_for(&["/var/tmp"])).unwrap();
    let bytes = request::read_request_file(&file, me()).unwrap().0;
    assert_eq!(parse_request(&bytes).unwrap().places, ["/var/tmp"]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_request_outside_a_private_folder_is_refused() {
    let root = sandbox("read-bad");
    let body = serde_json::to_vec(&request_for(&["/var/tmp"])).unwrap();
    // A folder without the app's name.
    let plain = root.join("plain");
    fs::create_dir_all(&plain).unwrap();
    fs::write(plain.join(request::REQUEST_NAME), &body).unwrap();
    // The right folder, but the file has another name.
    let dir = make_private_dir(&root).unwrap();
    fs::write(dir.join("other.json"), &body).unwrap();
    let bad = [
        plain.join(request::REQUEST_NAME),
        dir.join("other.json"),
        PathBuf::from(format!("{}/../{}", text(&dir), request::REQUEST_NAME)),
        PathBuf::from(request::REQUEST_NAME),
        dir.join("missing").join(request::REQUEST_NAME),
    ];
    for path in bad {
        assert!(request::read_request_file(&path, me()).is_err(), "{path:?}");
    }
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
#[test]
fn a_request_that_others_could_change_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let root = sandbox("read-perm");
    let body = serde_json::to_vec(&request_for(&["/var/tmp"])).unwrap();
    // A folder others can write to.
    let open = root.join(format!("{}open", request::DIR_PREFIX));
    fs::create_dir_all(&open).unwrap();
    fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
    fs::write(open.join(request::REQUEST_NAME), &body).unwrap();
    assert_eq!(
        request::read_request_file(&open.join(request::REQUEST_NAME), me()).err(),
        Some(request::RequestError::NotPrivate("folder permissions"))
    );
    // The request is a link to a file the person picked.
    let dir = make_private_dir(&root).unwrap();
    let target = root.join("target.json");
    fs::write(&target, &body).unwrap();
    std::os::unix::fs::symlink(&target, dir.join(request::REQUEST_NAME)).unwrap();
    assert!(request::read_request_file(&dir.join(request::REQUEST_NAME), me()).is_err());
    // The private folder is a link.
    let real = make_private_dir(&root.join("plain-parent").tap_mkdir()).unwrap();
    fs::write(real.join(request::REQUEST_NAME), &body).unwrap();
    let link = root.join(format!("{}link", request::DIR_PREFIX));
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(
        request::read_request_file(&link.join(request::REQUEST_NAME), me()).err(),
        Some(request::RequestError::NotPrivate("folder"))
    );
    // Someone else's request.
    let theirs = make_private_dir(&root.join("theirs").tap_mkdir()).unwrap();
    let file = write_request(&theirs, &request_for(&["/var/tmp"])).unwrap();
    let other = me().map(|uid| uid + 1);
    assert_eq!(
        request::read_request_file(&file, other).err(),
        Some(request::RequestError::NotPrivate("owner"))
    );
    assert!(request::read_request_file(&file, None).is_err());
    fs::remove_dir_all(&root).unwrap();
}

trait TapMkdir {
    fn tap_mkdir(self) -> Self;
}

impl TapMkdir for PathBuf {
    fn tap_mkdir(self) -> Self {
        fs::create_dir_all(&self).unwrap();
        self
    }
}

#[test]
fn the_answer_file_is_new_and_never_written_through_a_link() {
    let root = sandbox("answer");
    let dir = make_private_dir(&root).unwrap();
    let outcome = Outcome {
        done: vec!["/var/tmp".into()],
        ..Outcome::default()
    };
    request::write_outcome(&dir, &outcome).unwrap();
    let bytes = request::read_answer_file(&dir).unwrap();
    assert_eq!(request::parse_outcome(&bytes).unwrap(), outcome);
    // Never over a file already there.
    assert!(request::write_outcome(&dir, &outcome).is_err());
    #[cfg(unix)]
    {
        let other = make_private_dir(&root.join("b").tap_mkdir()).unwrap();
        let target = root.join("target.txt");
        fs::write(&target, b"keep").unwrap();
        std::os::unix::fs::symlink(&target, other.join(request::RESULT_NAME)).unwrap();
        assert!(request::write_outcome(&other, &outcome).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"keep");
        assert!(request::read_answer_file(&other).is_err());
    }
    assert!(request::parse_outcome(&vec![b' '; 70 * 1024]).is_err());
    assert!(request::parse_outcome(b"{\"done\": 5}").is_err());
    fs::remove_dir_all(&root).unwrap();
}

// The helper

#[test]
fn the_helper_cleans_only_what_the_list_allows_whatever_the_request_says() {
    let root = sandbox("helper");
    let (place, list) = one_place(&root);
    let precious = root.join("precious");
    fs::create_dir_all(&precious).unwrap();
    fs::write(precious.join("doc.txt"), b"keep me").unwrap();
    let request = request_for(&[
        &text(&place),
        &text(&precious),
        &format!("{}/../precious", text(&place)),
        &text(&place),
        "/etc",
        "",
    ]);
    let outcome = helper::clean(&request, &list, &FakeHost::default());
    assert_eq!(outcome.done, [text(&place)]);
    assert_eq!(outcome.refused.len(), 5);
    assert!(outcome.freed[&text(&place)] > 0);
    assert!(!place.join("old.bin").exists());
    assert!(place.is_dir(), "the place itself stays");
    assert!(precious.join("doc.txt").exists());
    fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
#[test]
fn the_helper_removes_links_inside_without_following_them() {
    let root = sandbox("helper-links");
    let (place, list) = one_place(&root);
    let precious = root.join("precious");
    fs::create_dir_all(&precious).unwrap();
    fs::write(precious.join("doc.txt"), b"keep me").unwrap();
    std::os::unix::fs::symlink(&precious, place.join("to-precious")).unwrap();
    let nested = place.join("nested");
    fs::create_dir_all(&nested).unwrap();
    std::os::unix::fs::symlink(&precious, nested.join("inner-link")).unwrap();
    fs::write(nested.join("big.bin"), vec![2u8; 9000]).unwrap();
    let outcome = helper::clean(&request_for(&[&text(&place)]), &list, &FakeHost::default());
    assert_eq!(outcome.done, [text(&place)]);
    assert!(!place.join("to-precious").exists());
    assert!(!nested.exists());
    assert!(precious.join("doc.txt").exists());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_never_delete_list_still_holds_as_administrator() {
    let root = sandbox("helper-rules");
    let (place, list) = one_place(&root);
    fs::write(place.join("mine.keep"), vec![3u8; 9000]).unwrap();
    let mut request = request_for(&[&text(&place)]);
    request.rules = vec![Rule {
        kind: RuleKind::Pattern,
        value: "*.keep".into(),
        note: String::new(),
    }];
    helper::clean(&request, &list, &FakeHost::default());
    assert!(place.join("mine.keep").exists());
    assert!(!place.join("old.bin").exists());
    // A rule over the whole place keeps all of it.
    fs::write(place.join("again.bin"), vec![1u8; 9000]).unwrap();
    request.rules = vec![Rule {
        kind: RuleKind::Path,
        value: text(&root.join("system")),
        note: String::new(),
    }];
    let outcome = helper::clean(&request, &list, &FakeHost::default());
    assert_eq!(outcome.refused, [text(&place)]);
    assert!(place.join("again.bin").exists());
    fs::remove_dir_all(&root).unwrap();
}

fn tool_place(root: &Path, fallback: Option<Sweep>) -> (PathBuf, AllowList) {
    let (place, _) = one_place(root);
    let list = AllowList::new(vec![Place {
        path: place.clone(),
        action: Action::Tool {
            name: "apt-get",
            args: &["clean"],
            fallback,
        },
    }]);
    (place, list)
}

#[test]
fn the_systems_own_tool_cleans_a_package_cache() {
    let root = sandbox("helper-tool");
    let (place, list) = tool_place(&root, Some(Sweep::new(0)));
    let host = FakeHost {
        tools: vec!["apt-get"],
        tool_ok: true,
        ..FakeHost::default()
    };
    let outcome = helper::clean(&request_for(&[&text(&place)]), &list, &host);
    assert_eq!(host.ran.borrow().as_slice(), ["apt-get clean"]);
    assert_eq!(outcome.done, [text(&place)]);
    // The fake tool removed nothing, so neither did the sweep.
    assert!(place.join("old.bin").exists());

    let failing = FakeHost {
        tools: vec!["apt-get"],
        ..FakeHost::default()
    };
    let outcome = helper::clean(&request_for(&[&text(&place)]), &list, &failing);
    assert_eq!(outcome.failed, [text(&place)]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn without_the_tool_the_sweep_runs_or_nothing_does() {
    let root = sandbox("helper-no-tool");
    let (place, list) = tool_place(&root, Some(Sweep::new(0)));
    let outcome = helper::clean(&request_for(&[&text(&place)]), &list, &FakeHost::default());
    assert_eq!(outcome.done, [text(&place)]);
    assert!(!place.join("old.bin").exists());

    let (place, list) = tool_place(&root, None);
    let outcome = helper::clean(&request_for(&[&text(&place)]), &list, &FakeHost::default());
    assert_eq!(outcome.failed, [text(&place)]);
    assert!(place.join("old.bin").exists());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_protected_entry_keeps_the_tool_away() {
    let root = sandbox("helper-tool-rules");
    let (place, list) = tool_place(&root, None);
    fs::write(place.join("mine.keep"), b"x").unwrap();
    let host = FakeHost {
        tools: vec!["apt-get"],
        tool_ok: true,
        ..FakeHost::default()
    };
    let mut request = request_for(&[&text(&place)]);
    request.rules = vec![Rule {
        kind: RuleKind::Pattern,
        value: "*.keep".into(),
        note: String::new(),
    }];
    let outcome = helper::clean(&request, &list, &host);
    assert!(host.ran.borrow().is_empty());
    assert_eq!(outcome.refused, [text(&place)]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_update_cache_waits_for_its_service() {
    let root = sandbox("helper-update");
    let (place, _) = one_place(&root);
    let list = AllowList::new(vec![Place {
        path: place.clone(),
        action: Action::WindowsUpdate(Sweep::new(0)),
    }]);
    let request = request_for(&[&text(&place)]);

    let busy = FakeHost::default();
    let outcome = helper::clean(&request, &list, &busy);
    assert!(outcome.update_service_busy);
    assert_eq!(outcome.failed, [text(&place)]);
    assert!(place.join("old.bin").exists());

    let stopped_now = FakeHost {
        stop: Some(ServiceStop::StoppedNow),
        ..FakeHost::default()
    };
    let outcome = helper::clean(&request, &list, &stopped_now);
    assert_eq!(outcome.done, [text(&place)]);
    assert!(!place.join("old.bin").exists());
    assert!(stopped_now.started.get(), "the service is started again");

    fs::write(place.join("old.bin"), vec![1u8; 9000]).unwrap();
    let was_stopped = FakeHost {
        stop: Some(ServiceStop::WasStopped),
        ..FakeHost::default()
    };
    helper::clean(&request, &list, &was_stopped);
    assert!(!place.join("old.bin").exists());
    assert!(
        !was_stopped.started.get(),
        "a stopped service stays stopped"
    );
    fs::remove_dir_all(&root).unwrap();
}

// The whole round, with the prompt stood in for

/// Runs the helper in this process, as pkexec or UAC would after the password.
struct InProcess<'a> {
    list: &'a AllowList,
    answer: Option<ElevationError>,
    asked: Cell<usize>,
}

impl Elevator for InProcess<'_> {
    fn run(&self, file: &Path) -> Result<Vec<u8>, ElevationError> {
        self.asked.set(self.asked.get() + 1);
        if let Some(error) = self.answer {
            return Err(error);
        }
        let (outcome, _held) = helper::answer(file, me(), self.list, &FakeHost::default())
            .map_err(|_| ElevationError::Failed)?;
        Ok(serde_json::to_vec(&outcome).unwrap())
    }
}

#[test]
fn one_prompt_cleans_the_places_and_leaves_no_files_behind() {
    let root = sandbox("round");
    let (place, list) = one_place(&root);
    let temp = root.join("tmp").tap_mkdir();
    let elevator = InProcess {
        list: &list,
        answer: None,
        asked: Cell::new(0),
    };
    let places = vec![text(&place), "/etc".to_string()];
    let outcome = clean_with(&list, &places, &[], &root, &temp, &elevator).unwrap();
    assert_eq!(elevator.asked.get(), 1);
    assert_eq!(outcome.done, [text(&place)]);
    assert_eq!(outcome.refused, ["/etc"]);
    assert!(!place.join("old.bin").exists());
    assert_eq!(
        fs::read_dir(&temp).unwrap().count(),
        0,
        "the private folder is gone"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_cancelled_prompt_cleans_nothing() {
    let root = sandbox("round-cancel");
    let (place, list) = one_place(&root);
    let temp = root.join("tmp").tap_mkdir();
    let elevator = InProcess {
        list: &list,
        answer: Some(ElevationError::Cancelled),
        asked: Cell::new(0),
    };
    let result = clean_with(&list, &[text(&place)], &[], &root, &temp, &elevator);
    assert_eq!(result, Err(ElevationError::Cancelled));
    assert!(place.join("old.bin").exists());
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 0);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nothing_on_the_list_means_no_prompt() {
    let root = sandbox("round-none");
    let (_, list) = one_place(&root);
    let elevator = InProcess {
        list: &list,
        answer: None,
        asked: Cell::new(0),
    };
    let outcome = clean_with(&list, &["/etc".to_string()], &[], &root, &root, &elevator).unwrap();
    assert_eq!(elevator.asked.get(), 0);
    assert_eq!(outcome.refused, ["/etc"]);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_answer_about_places_not_asked_for_is_ignored() {
    let root = sandbox("round-answer");
    let (place, list) = one_place(&root);
    let temp = root.join("tmp").tap_mkdir();

    /// A helper that answers more than it was asked.
    struct Boasting;
    impl Elevator for Boasting {
        fn run(&self, _file: &Path) -> Result<Vec<u8>, ElevationError> {
            let outcome = Outcome {
                done: vec!["/etc".into()],
                freed: [("/etc".to_string(), 1 << 40)].into(),
                ..Outcome::default()
            };
            Ok(serde_json::to_vec(&outcome).unwrap())
        }
    }
    let outcome = clean_with(&list, &[text(&place)], &[], &root, &temp, &Boasting).unwrap();
    assert!(outcome.done.is_empty());
    assert!(outcome.freed.is_empty());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn only_the_helper_flag_starts_the_helper() {
    let args = |list: &[&str]| {
        list.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    };
    assert_eq!(helper_from_args(args(&["allclean"])), None);
    assert_eq!(helper_from_args(args(&["allclean", "--background"])), None);
    assert_eq!(
        helper_from_args(args(&["allclean", HELPER_FLAG])),
        Some(helper::EXIT_BAD_REQUEST)
    );
    assert_eq!(
        helper_from_args(args(&["allclean", HELPER_FLAG, "a", "b"])),
        Some(helper::EXIT_BAD_REQUEST)
    );
    assert_eq!(
        helper_from_args(args(&["allclean", HELPER_FLAG, "/nowhere/request.json"])),
        Some(helper::EXIT_BAD_REQUEST)
    );
}
