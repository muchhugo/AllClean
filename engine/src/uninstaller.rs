//! Lists installed apps with the files they keep in the user's Library and home folder, so
//! an app and its leftovers can go to the Trash together. Files named after the bundle id are
//! the app's for sure. Files named like the app ("Application Support/minecraft" for the
//! Minecraft Launcher) are offered too, marked as found by name so the person looks first.
//! Anything more than one installed app could own is never offered.
//!
//! What an app leaves outside the home folder (launch daemons, helper tools, receipts) is
//! listed apart, since only an administrator can remove it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::apps::{InstalledApps, normalize};
use crate::fsutil;
use crate::model::{
    AppsRequest, AppsResult, EmptyFolderRequest, EmptyFolderResult, InstalledApp, Leftover,
    LeftoverKind, SystemRemovalRequest, SystemRemovalResult, UnloadAgentsRequest,
    UnloadAgentsResult,
};
use crate::options::Exclusions;

use matching::{AppIdentity, Candidate};
use runner::CommandRunner;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) mod matching;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) mod runner;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod system;
mod vendor;

pub fn list_apps(request: &AppsRequest, progress: &mut dyn FnMut(&str)) -> AppsResult {
    list_apps_cancellable(request, progress, &AtomicBool::new(false))
}

/// Same as [`list_apps`], but stops soon after `cancel` becomes true: it is checked before
/// each app is measured. A stopped listing returns no apps and `cancelled: true`.
pub fn list_apps_cancellable(
    request: &AppsRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> AppsResult {
    platform::list_apps(request, progress, cancel)
}

/// Removes what an app left outside the home folder, behind one administrator prompt. Each
/// item must still be one the uninstaller finds for that app, or it stays.
pub fn remove_system_leftovers(request: &SystemRemovalRequest) -> SystemRemovalResult {
    platform::remove_system_leftovers(request)
}

/// Stops the person's launch agents about to go to the Trash with an uninstall.
pub fn unload_launch_agents(request: &UnloadAgentsRequest) -> UnloadAgentsResult {
    platform::unload_launch_agents(request)
}

/// Removes the folder an uninstalled app sat in, once nothing but a `.DS_Store` is left.
pub fn remove_empty_app_folder(request: &EmptyFolderRequest) -> EmptyFolderResult {
    let home = home_of(request.home.as_deref());
    let roots = app_roots(&request.app_dirs, &home);
    EmptyFolderResult {
        removed: vendor::remove_if_empty(Path::new(&request.path), &roots),
    }
}

fn home_of(home: Option<&str>) -> PathBuf {
    home.map(PathBuf::from).unwrap_or_else(fsutil::home)
}

/// The Applications folders apps are listed from.
fn app_roots(app_dirs: &[String], home: &Path) -> Vec<PathBuf> {
    if app_dirs.is_empty() {
        vec![PathBuf::from("/Applications"), home.join("Applications")]
    } else {
        app_dirs.iter().map(PathBuf::from).collect()
    }
}

/// A bundle id becomes part of a path, so it may only hold the characters bundle ids are
/// made of. Apple asks for letters, digits, dots and hyphens, but older apps use `_` too.
pub(crate) fn is_safe_bundle_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// An app bundle found in an Applications folder.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct Bundle {
    pub path: PathBuf,
    pub identity: AppIdentity,
    pub version: Option<String>,
}

/// Where a listing looks.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) struct Places {
    pub home: PathBuf,
    pub app_roots: Vec<PathBuf>,
    /// `/Library`, or `None` to stay inside the home folder.
    pub system_library: Option<PathBuf>,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
impl Places {
    fn of(request: &AppsRequest) -> Places {
        let home = home_of(request.home.as_deref());
        let system_library = match (&request.system_root, &request.home) {
            (Some(root), _) => Some(Path::new(root).join("Library")),
            (None, None) => Some(PathBuf::from("/Library")),
            (None, Some(_)) => None,
        };
        Places {
            app_roots: app_roots(&request.app_dirs, &home),
            home,
            system_library,
        }
    }
}

/// Lists `bundles` with what they keep. `others` are apps that are never listed (Apple's,
/// in `/System/Applications`), but whose files count as taken.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn list_bundles(
    request: &AppsRequest,
    places: &Places,
    mut bundles: Vec<Bundle>,
    others: Vec<AppIdentity>,
    runner: &dyn CommandRunner,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> AppsResult {
    let stopped = || AppsResult {
        cancelled: true,
        ..AppsResult::default()
    };
    if matching::has_team_named_items(&places.home) && !fill_team_ids(&mut bundles, runner, cancel)
    {
        return stopped();
    }
    let home = &places.home;
    let exclusions = Exclusions::new(&request.rules, home);
    let own_id = request.own_bundle_id.to_lowercase();
    let running = Running::of(request);

    // Every bundle takes part, listed or not, so files that two copies of an app or two
    // apps with one name could own are never offered with either of them.
    let identities: Vec<AppIdentity> = bundles
        .iter()
        .map(|b| b.identity.clone())
        .chain(others)
        .collect();
    let tools = InstalledApps::command_line_tools(home);
    let found = matching::find_leftovers(home, &identities, &tools);
    let mut outside = places
        .system_library
        .as_deref()
        .map(|library| {
            system::find_system_leftovers(&system::SystemIndex::read(library, runner), &identities)
        })
        .unwrap_or_default()
        .into_iter();
    let lib = home.join("Library");

    let mut apps = Vec::new();
    for (bundle, candidates) in bundles.into_iter().zip(found) {
        let system_leftovers = outside.next().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            return stopped();
        }
        let id = bundle.identity.bundle_id.to_lowercase();
        if id.starts_with("com.apple.") || (!own_id.is_empty() && id == own_id) {
            continue;
        }
        if exclusions.is_excluded(&bundle.path) {
            continue;
        }
        progress(&bundle.identity.name);
        let (size, _) = fsutil::measure(&bundle.path);
        let candidates: Vec<Candidate> = candidates
            .into_iter()
            .filter(|c| !exclusions.is_excluded(&c.path))
            .collect();
        let caches: Vec<Leftover> = matching::cache_paths(&lib, &candidates)
            .into_iter()
            .filter(|c| !exclusions.is_excluded(&c.path))
            .map(|c| measured(c, LeftoverKind::Cache))
            .collect();
        let leftovers: Vec<Leftover> = candidates
            .into_iter()
            .map(|c| {
                let kind = matching::kind_of(&lib, &c.path);
                measured(c, kind)
            })
            .collect();
        let system_leftovers = system_leftovers
            .into_iter()
            .filter(|l| {
                l.kind == crate::model::SystemLeftoverKind::Receipt
                    || !exclusions.is_excluded(Path::new(&l.path))
            })
            .collect();
        let vendor_folder = vendor::empty_vendor_folder(&bundle.path, &places.app_roots)
            .filter(|f| !exclusions.is_excluded(f))
            .map(|f| f.to_string_lossy().into_owned());
        let leftover_size = leftovers.iter().map(|l| l.size).sum();
        let cache_size = caches.iter().map(|l| l.size).sum();
        apps.push(InstalledApp {
            path: bundle.path.to_string_lossy().into_owned(),
            running: running.has(&bundle.identity),
            name: bundle.identity.name,
            bundle_id: bundle.identity.bundle_id,
            version: bundle.version,
            size,
            leftovers,
            leftover_size,
            caches,
            cache_size,
            system_leftovers,
            vendor_folder,
        });
    }
    apps.sort_by_key(|a| std::cmp::Reverse(a.size + a.leftover_size));
    AppsResult {
        apps,
        supported: true,
        cancelled: false,
    }
}

/// Reads the team that signs each bundle, a few at a time. Apple's own apps are skipped.
/// False when `cancel` stopped it.
fn fill_team_ids(bundles: &mut [Bundle], runner: &dyn CommandRunner, cancel: &AtomicBool) -> bool {
    let workers = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 8);
    let chunk = bundles.len().div_ceil(workers).max(1);
    std::thread::scope(|scope| {
        for part in bundles.chunks_mut(chunk) {
            scope.spawn(move || {
                for bundle in part {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    let id = bundle.identity.bundle_id.to_lowercase();
                    if id.starts_with("com.apple.") {
                        continue;
                    }
                    if let Some(path) = bundle.path.to_str() {
                        bundle.identity.team_id = runner::team_id(runner, path);
                    }
                }
            });
        }
    });
    !cancel.load(Ordering::Relaxed)
}

/// The apps open right now, as the interface sent them.
struct Running {
    ids: HashSet<String>,
    names: HashSet<String>,
}

impl Running {
    fn of(request: &AppsRequest) -> Running {
        Running {
            ids: request
                .running
                .bundle_ids
                .iter()
                .map(|s| s.to_lowercase())
                .collect(),
            names: request.running.names.iter().map(|s| normalize(s)).collect(),
        }
    }

    /// The app, or a helper or agent of it (an id starting with the app's id), is open. An
    /// app without a bundle id is matched by its name.
    fn has(&self, app: &AppIdentity) -> bool {
        let id = app.bundle_id.to_lowercase();
        if id.is_empty() {
            return self.names.contains(&normalize(&app.name));
        }
        let helper = format!("{id}.");
        self.ids.contains(&id) || self.ids.iter().any(|open| open.starts_with(&helper))
    }
}

fn measured(candidate: Candidate, kind: LeftoverKind) -> Leftover {
    Leftover {
        size: fsutil::measure(&candidate.path).0,
        path: candidate.path.to_string_lossy().into_owned(),
        kind,
        matched_by: candidate.matched_by,
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicBool;

    use super::matching::AppIdentity;
    use super::runner::SystemRunner;
    use super::{Bundle, Places, is_safe_bundle_id, system};
    use crate::apps::read_info_plist;
    use crate::fsutil;
    use crate::model::{
        AppsRequest, AppsResult, SystemRemovalRequest, SystemRemovalResult, UnloadAgentsRequest,
        UnloadAgentsResult,
    };

    pub fn list_apps(
        request: &AppsRequest,
        progress: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> AppsResult {
        let places = Places::of(request);
        let mut bundles = Vec::new();
        for root in &places.app_roots {
            collect_bundles(root, 1, &mut bundles);
        }
        // Apple's apps are never listed, but their files are theirs.
        let system_dirs: Vec<PathBuf> = if request.app_dirs.is_empty() {
            vec![PathBuf::from("/System/Applications")]
        } else {
            request.system_app_dirs.iter().map(PathBuf::from).collect()
        };
        let mut system_bundles = Vec::new();
        for root in &system_dirs {
            collect_bundles(root, 1, &mut system_bundles);
        }
        let others: Vec<AppIdentity> = system_bundles.into_iter().map(|b| b.identity).collect();
        super::list_bundles(
            request,
            &places,
            bundles,
            others,
            &SystemRunner,
            progress,
            cancel,
        )
    }

    pub fn remove_system_leftovers(request: &SystemRemovalRequest) -> SystemRemovalResult {
        let root = request.system_root.as_deref().unwrap_or("/");
        system::remove(
            request,
            &Path::new(root).join("Library"),
            system::current_uid(),
            &SystemRunner,
        )
    }

    pub fn unload_launch_agents(request: &UnloadAgentsRequest) -> UnloadAgentsResult {
        let home = super::home_of(request.home.as_deref());
        UnloadAgentsResult {
            unloaded: system::unload_agents(
                &request.paths,
                &home,
                system::current_uid(),
                &SystemRunner,
            ),
        }
    }

    fn collect_bundles(dir: &Path, depth: u32, out: &mut Vec<Bundle>) {
        for p in fsutil::children(dir) {
            if fsutil::file_name(&p).starts_with('.') {
                continue;
            }
            if fsutil::extension(&p) == "app" {
                if let Some(bundle) = read_bundle(&p) {
                    out.push(bundle);
                }
            } else if depth > 0 && fsutil::is_real_dir(&p) {
                collect_bundles(&p, depth - 1, out);
            }
        }
    }

    /// An app without a bundle id, or with one that can't safely be part of a path, is still
    /// listed: only its files named after the id are not looked for.
    fn read_bundle(path: &Path) -> Option<Bundle> {
        if !fsutil::is_real_dir(path) {
            return None;
        }
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        let info = read_info_plist(path);
        let dict = info.as_ref().and_then(|i| i.as_dictionary());
        let text = |key: &str| {
            dict.and_then(|d| d.get(key))
                .and_then(|v| v.as_string())
                .map(str::to_owned)
        };
        Some(Bundle {
            path: path.to_path_buf(),
            identity: AppIdentity {
                name: text("CFBundleDisplayName")
                    .or_else(|| text("CFBundleName"))
                    .unwrap_or_else(|| stem.clone()),
                file_stem: stem,
                bundle_id: text("CFBundleIdentifier")
                    .filter(|id| is_safe_bundle_id(id))
                    .unwrap_or_default(),
                executable: text("CFBundleExecutable").unwrap_or_default(),
                team_id: None,
            },
            version: text("CFBundleShortVersionString"),
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::sync::atomic::AtomicBool;

    use crate::model::{
        AppsRequest, AppsResult, SystemRemovalRequest, SystemRemovalResult, UnloadAgentsRequest,
        UnloadAgentsResult,
    };

    pub fn list_apps(
        _request: &AppsRequest,
        _progress: &mut dyn FnMut(&str),
        _cancel: &AtomicBool,
    ) -> AppsResult {
        AppsResult::default()
    }

    pub fn remove_system_leftovers(request: &SystemRemovalRequest) -> SystemRemovalResult {
        SystemRemovalResult {
            done: Vec::new(),
            failed: request.items.iter().map(|i| i.path.clone()).collect(),
            cancelled: false,
        }
    }

    pub fn unload_launch_agents(_request: &UnloadAgentsRequest) -> UnloadAgentsResult {
        UnloadAgentsResult::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MatchKind, SystemLeftoverKind};
    use runner::fake::FakeRunner;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mac-uninstaller-list-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"data").unwrap();
    }

    /// A bundle at `<dir>/<name>.app`, as the Mac's listing would read it.
    fn bundle(dir: &Path, name: &str, id: &str) -> Bundle {
        let path = dir.join(format!("{name}.app"));
        write(&path.join("Contents/MacOS").join(name));
        Bundle {
            path,
            identity: AppIdentity {
                name: name.into(),
                file_stem: name.into(),
                bundle_id: id.into(),
                executable: name.into(),
                team_id: None,
            },
            version: None,
        }
    }

    struct Mac {
        base: PathBuf,
        home: PathBuf,
        apps: PathBuf,
    }

    impl Mac {
        fn new(name: &str) -> Mac {
            let base = sandbox(name);
            Mac {
                home: base.join("home"),
                apps: base.join("Applications"),
                base,
            }
        }

        fn request(&self) -> AppsRequest {
            AppsRequest {
                home: Some(self.home.to_string_lossy().into_owned()),
                own_bundle_id: "io.github.muchhugo.allclean".into(),
                ..AppsRequest::default()
            }
        }

        fn places(&self, system: bool) -> Places {
            Places {
                home: self.home.clone(),
                app_roots: vec![self.apps.clone()],
                system_library: system.then(|| self.base.join("Library")),
            }
        }

        fn list(
            &self,
            request: &AppsRequest,
            system: bool,
            bundles: Vec<Bundle>,
            others: Vec<AppIdentity>,
            runner: &dyn CommandRunner,
        ) -> AppsResult {
            list_bundles(
                request,
                &self.places(system),
                bundles,
                others,
                runner,
                &mut |_| {},
                &AtomicBool::new(false),
            )
        }
    }

    impl Drop for Mac {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn app<'a>(result: &'a AppsResult, name: &str) -> &'a InstalledApp {
        result
            .apps
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("{name} not listed: {result:?}"))
    }

    #[test]
    fn apps_with_an_underscore_or_no_bundle_id_are_still_listed() {
        assert!(is_safe_bundle_id("com.example.my_app"));
        assert!(!is_safe_bundle_id("com.example/../x"));
        assert!(!is_safe_bundle_id(""));
        let mac = Mac::new("ids");
        write(&mac.home.join("Library/Application Support/Old Tool/state"));
        let bundles = vec![
            bundle(&mac.apps, "Old Tool", ""),
            bundle(&mac.apps, "Mine", "com.example.my_app"),
        ];
        let result = mac.list(
            &mac.request(),
            false,
            bundles,
            Vec::new(),
            &FakeRunner::default(),
        );
        assert_eq!(result.apps.len(), 2, "{result:?}");
        let old = app(&result, "Old Tool");
        assert_eq!(old.bundle_id, "");
        assert_eq!(old.leftovers.len(), 1, "{old:?}");
        assert_eq!(old.leftovers[0].matched_by, MatchKind::Name);
    }

    #[test]
    fn apples_own_apps_count_as_owners_without_being_listed() {
        let mac = Mac::new("system-apps");
        write(&mac.home.join("Library/Application Support/Chess/games"));
        let chess = || vec![bundle(&mac.apps, "Chess", "com.acme.chess")];
        let alone = mac.list(
            &mac.request(),
            false,
            chess(),
            Vec::new(),
            &FakeRunner::default(),
        );
        assert_eq!(app(&alone, "Chess").leftovers.len(), 1, "{alone:?}");

        let apple = bundle(&mac.base.join("System"), "Chess", "com.apple.Chess").identity;
        let shared = mac.list(
            &mac.request(),
            false,
            chess(),
            vec![apple],
            &FakeRunner::default(),
        );
        assert_eq!(shared.apps.len(), 1, "{shared:?}");
        assert!(app(&shared, "Chess").leftovers.is_empty(), "{shared:?}");
    }

    #[test]
    fn an_open_helper_or_agent_counts_as_the_app_running() {
        let mac = Mac::new("running");
        let mut request = mac.request();
        request.running.bundle_ids = vec![
            "com.acme.Notepad.helper".into(),
            "com.acme.notepadpro".into(),
        ];
        let bundles = vec![
            bundle(&mac.apps, "Notepad", "com.acme.notepad"),
            bundle(&mac.apps, "Sketch", "com.acme.sketch"),
        ];
        let result = mac.list(&request, false, bundles, Vec::new(), &FakeRunner::default());
        assert!(app(&result, "Notepad").running);
        assert!(!app(&result, "Sketch").running);
    }

    #[test]
    fn the_signing_team_is_read_only_when_the_library_has_team_folders() {
        let mac = Mac::new("teams");
        let word = || bundle(&mac.apps, "Word", "com.microsoft.word");
        let codesign =
            |b: &Bundle| format!("/usr/bin/codesign -dv --verbose=2 {}", b.path.display());
        let runner = FakeRunner::default().answer(
            &codesign(&word()),
            "",
            "TeamIdentifier=UBF8T346G9\n",
            true,
        );
        let result = mac.list(&mac.request(), false, vec![word()], Vec::new(), &runner);
        assert!(runner.calls_to("/usr/bin/codesign").is_empty());
        assert!(app(&result, "Word").leftovers.is_empty());

        write(
            &mac.home
                .join("Library/Group Containers/UBF8T346G9.Office/db"),
        );
        let result = mac.list(&mac.request(), false, vec![word()], Vec::new(), &runner);
        let leftovers = &app(&result, "Word").leftovers;
        assert_eq!(leftovers.len(), 1, "{leftovers:?}");
        assert_eq!(leftovers[0].matched_by, MatchKind::Team);

        // A second app of the same team shares the container, so neither offers it.
        let excel = bundle(&mac.apps, "Excel", "com.microsoft.excel");
        let runner = runner.answer(&codesign(&excel), "", "TeamIdentifier=UBF8T346G9\n", true);
        let result = mac.list(
            &mac.request(),
            false,
            vec![word(), excel],
            Vec::new(),
            &runner,
        );
        assert!(
            result.apps.iter().all(|a| a.leftovers.is_empty()),
            "{result:?}"
        );
    }

    #[test]
    fn system_leftovers_and_the_vendor_folder_are_listed_apart() {
        let mac = Mac::new("system");
        let lib = mac.base.join("Library");
        write(&lib.join("LaunchDaemons/com.acme.notepad.helper.plist"));
        write(&lib.join("PrivilegedHelperTools/com.acme.notepad.helper"));
        write(&mac.apps.join("Acme Notepad/.DS_Store"));
        let runner = FakeRunner::default().answer(
            "/usr/sbin/pkgutil --pkgs",
            "com.acme.notepad.pkg\n",
            "",
            true,
        );
        let notepad = || {
            bundle(
                &mac.apps.join("Acme Notepad"),
                "Notepad",
                "com.acme.notepad",
            )
        };
        let result = mac.list(&mac.request(), true, vec![notepad()], Vec::new(), &runner);
        let listed = app(&result, "Notepad");
        let mut kinds: Vec<SystemLeftoverKind> =
            listed.system_leftovers.iter().map(|l| l.kind).collect();
        kinds.sort_by_key(|k| format!("{k:?}"));
        assert_eq!(
            kinds,
            vec![
                SystemLeftoverKind::HelperTool,
                SystemLeftoverKind::LaunchDaemon,
                SystemLeftoverKind::Receipt
            ]
        );
        assert!(listed.leftovers.is_empty(), "{listed:?}");
        assert_eq!(
            listed.vendor_folder.as_deref(),
            Some(&*mac.apps.join("Acme Notepad").to_string_lossy())
        );

        // A different home folder alone never reads the system Library.
        let runner = FakeRunner::default();
        let result = mac.list(&mac.request(), false, vec![notepad()], Vec::new(), &runner);
        assert!(app(&result, "Notepad").system_leftovers.is_empty());
        assert!(runner.calls().is_empty(), "{:?}", runner.calls());
        let places = Places::of(&mac.request());
        assert_eq!(places.system_library, None);
    }
}
