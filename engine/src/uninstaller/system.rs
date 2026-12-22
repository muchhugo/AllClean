//! What an app leaves outside the home folder: launch daemons and agents in `/Library`, its
//! privileged helper tool, its folder in `/Library/Application Support` and its installer
//! receipts. Only an administrator can remove these, so they are removed behind one macOS
//! password prompt, with a shell command built here from paths this module found itself.
//!
//! Pure path logic plus a [`CommandRunner`], so it builds and is tested on every system.
//! Like the home folder's leftovers, anything more than one installed app could own is
//! never offered, and a link is never followed.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::matching::{AppIdentity, is_usable_key};
use super::runner::{self, CommandRunner};
use crate::apps::normalize;
use crate::fsutil;
use crate::model::{SystemLeftover, SystemLeftoverKind, SystemRemovalRequest, SystemRemovalResult};

/// How deep a folder in Application Support is searched for an app bundle. One that holds an
/// app (like Microsoft's AutoUpdate) serves more than the app being removed.
const APP_SEARCH_DEPTH: u32 = 3;

/// The system Library listed once, so each app's lookups are cheap.
pub(crate) struct SystemIndex {
    daemons: Vec<PathBuf>,
    agents: Vec<PathBuf>,
    helpers: Vec<PathBuf>,
    app_support: Vec<PathBuf>,
    packages: Vec<String>,
}

impl SystemIndex {
    /// Reads `library` (`/Library` on a Mac) and the installer receipts.
    pub(crate) fn read(library: &Path, runner: &dyn CommandRunner) -> SystemIndex {
        let folder = |name: &str| real_children(library, name);
        SystemIndex {
            daemons: folder("LaunchDaemons"),
            agents: folder("LaunchAgents"),
            helpers: folder("PrivilegedHelperTools"),
            app_support: folder("Application Support"),
            packages: runner::package_ids(runner),
        }
    }

    /// Everything outside the home folder the app could own, before checking whether another
    /// app could own it too. Sizes are not measured yet.
    pub(crate) fn candidates(&self, app: &AppIdentity) -> Vec<SystemLeftover> {
        let mut found = Vec::new();
        let id = app.bundle_id.to_lowercase();
        let item = |kind, path: &Path| SystemLeftover {
            kind,
            path: path.to_string_lossy().into_owned(),
            size: 0,
        };
        if !id.is_empty() {
            let launch_job = |p: &&PathBuf| {
                fsutil::is_regular_file(p)
                    && fsutil::file_name(p)
                        .to_lowercase()
                        .strip_suffix(".plist")
                        .is_some_and(|stem| is_named_after(stem, &id))
            };
            for path in self.daemons.iter().filter(launch_job) {
                found.push(item(SystemLeftoverKind::LaunchDaemon, path));
            }
            for path in self.agents.iter().filter(launch_job) {
                found.push(item(SystemLeftoverKind::LaunchAgent, path));
            }
            for path in self.helpers.iter().filter(|p| {
                fsutil::is_regular_file(p)
                    && is_named_after(&fsutil::file_name(p).to_lowercase(), &id)
            }) {
                found.push(item(SystemLeftoverKind::HelperTool, path));
            }
            if !id.starts_with("com.apple.") {
                for package in self
                    .packages
                    .iter()
                    .filter(|p| is_named_after(&p.to_lowercase(), &id))
                {
                    found.push(SystemLeftover {
                        kind: SystemLeftoverKind::Receipt,
                        path: package.clone(),
                        size: 0,
                    });
                }
            }
        }
        let keys = support_keys(app);
        for path in self.app_support.iter().filter(|p| {
            fsutil::is_real_dir(p)
                && keys.contains(&normalize(&fsutil::file_name(p)))
                && !holds_app(p, APP_SEARCH_DEPTH)
        }) {
            found.push(item(SystemLeftoverKind::AppSupport, path));
        }
        found.retain(|f| f.kind == SystemLeftoverKind::Receipt || is_command_safe(&f.path));
        found
    }
}

/// `name` (lowercase) is the bundle id itself or the id followed by more parts, like
/// `com.acme.app.helper` for `com.acme.app`. Never `com.acme.apppro`.
fn is_named_after(name: &str, id: &str) -> bool {
    name == id
        || name
            .strip_prefix(id)
            .and_then(|rest| rest.strip_prefix('.'))
            .is_some_and(|rest| !rest.is_empty())
}

/// The exact names the app's folder in `/Library/Application Support` can have: the app's
/// name, its file name or its vendor ("Blackmagic Design" for `com.blackmagic-design.x`),
/// never a vendor many apps share or a generic word.
fn support_keys(app: &AppIdentity) -> HashSet<String> {
    let vendor = app.bundle_id.split('.').nth(1).unwrap_or_default();
    [app.name.as_str(), app.file_stem.as_str(), vendor]
        .iter()
        .map(|n| normalize(n))
        .filter(|key| is_usable_key(key))
        .collect()
}

/// The items of `library/<name>`, only when neither is a link.
fn real_children(library: &Path, name: &str) -> Vec<PathBuf> {
    let dir = library.join(name);
    if fsutil::is_real_dir(library) && fsutil::is_real_dir(&dir) {
        fsutil::children(&dir)
    } else {
        Vec::new()
    }
}

fn holds_app(dir: &Path, depth: u32) -> bool {
    fsutil::children(dir).iter().any(|p| {
        fsutil::is_real_dir(p)
            && (fsutil::extension(p) == "app" || (depth > 0 && holds_app(p, depth - 1)))
    })
}

/// Each app's leftovers outside the home folder, in the order of `apps`, measured. Something
/// more than one app could own is left out for all of them. Every app on the disk belongs in
/// `apps`, Apple's included, as with [`super::matching::find_leftovers`].
pub(crate) fn find_system_leftovers(
    index: &SystemIndex,
    apps: &[AppIdentity],
) -> Vec<Vec<SystemLeftover>> {
    let found: Vec<Vec<SystemLeftover>> = apps.iter().map(|app| index.candidates(app)).collect();
    let mut owners: HashMap<String, HashSet<usize>> = HashMap::new();
    for (app, list) in found.iter().enumerate() {
        for item in list {
            owners.entry(claim_key(item)).or_default().insert(app);
        }
    }
    found
        .into_iter()
        .enumerate()
        .map(|(app, list)| {
            list.into_iter()
                .filter(|item| owners[&claim_key(item)].iter().all(|&o| o == app))
                .map(|mut item| {
                    if item.kind != SystemLeftoverKind::Receipt {
                        item.size = fsutil::measure(Path::new(&item.path)).0;
                    }
                    item
                })
                .collect()
        })
        .collect()
}

fn claim_key(item: &SystemLeftover) -> String {
    match item.kind {
        SystemLeftoverKind::Receipt => format!("pkg:{}", item.path.to_lowercase()),
        _ => item.path.to_lowercase(),
    }
}

/// A path can go into the command only when it is absolute, plain text and free of control
/// characters (a newline would end the command).
fn is_command_safe(path: &str) -> bool {
    path.starts_with('/') && !path.chars().any(char::is_control) && !path.contains("/../")
}

/// `text` as one word for the shell, whatever it holds: in single quotes, with each single
/// quote written as `'\''`. `None` for text with control characters.
pub(crate) fn shell_quote(text: &str) -> Option<String> {
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    Some(format!("'{}'", text.replace('\'', r"'\''")))
}

/// The command that removes `items`, run as root. Launch jobs are stopped before their file
/// goes; a failure on one item never stops the others. `uid` is the person's user id, whose
/// session runs the launch agents. `None` if any item can't be quoted.
pub(crate) fn admin_script(items: &[SystemLeftover], uid: u32) -> Option<String> {
    let mut ordered: Vec<&SystemLeftover> = items.iter().collect();
    ordered.sort_by_key(|item| step_order(item.kind));
    let mut lines = Vec::new();
    for item in ordered {
        let quoted = shell_quote(&item.path)?;
        lines.push(match item.kind {
            SystemLeftoverKind::LaunchDaemon => format!(
                "{} bootout system {quoted} 2>/dev/null; /bin/rm -f {quoted}",
                runner::LAUNCHCTL
            ),
            SystemLeftoverKind::LaunchAgent => format!(
                "{} bootout gui/{uid} {quoted} 2>/dev/null; /bin/rm -f {quoted}",
                runner::LAUNCHCTL
            ),
            SystemLeftoverKind::HelperTool => format!("/bin/rm -f {quoted}"),
            SystemLeftoverKind::AppSupport => format!("/bin/rm -rf {quoted}"),
            SystemLeftoverKind::Receipt => {
                format!("{} --forget {quoted} >/dev/null 2>&1", runner::PKGUTIL)
            }
        });
    }
    // The result is read from the disk afterwards, not from the last command's status.
    lines.push("true".into());
    Some(lines.join("\n"))
}

fn step_order(kind: SystemLeftoverKind) -> u8 {
    match kind {
        SystemLeftoverKind::LaunchDaemon | SystemLeftoverKind::LaunchAgent => 0,
        SystemLeftoverKind::HelperTool => 1,
        SystemLeftoverKind::AppSupport => 2,
        SystemLeftoverKind::Receipt => 3,
    }
}

/// The AppleScript that runs its first argument as root, asking for the password with its
/// second. The command travels as an argument, so nothing in it is read as AppleScript.
const ADMIN_SCRIPT_LINES: [&str; 3] = [
    "on run argv",
    "do shell script (item 1 of argv) with prompt (item 2 of argv) with administrator privileges",
    "end run",
];

/// Removes the chosen items behind one password prompt. Each one must still be an item the
/// uninstaller finds for the app in `library` right now (same kind, same path, not a link),
/// or it is refused and left alone. `uid` is the person's user id.
pub(crate) fn remove(
    request: &SystemRemovalRequest,
    library: &Path,
    uid: u32,
    runner: &dyn CommandRunner,
) -> SystemRemovalResult {
    let all: Vec<String> = request.items.iter().map(|i| i.path.clone()).collect();
    let refuse_all = || SystemRemovalResult {
        done: Vec::new(),
        failed: all.clone(),
        cancelled: false,
    };
    if !super::is_safe_bundle_id(&request.bundle_id) && !request.bundle_id.is_empty() {
        return refuse_all();
    }
    let app = AppIdentity {
        name: request.name.clone(),
        file_stem: request.file_stem.clone(),
        bundle_id: request.bundle_id.clone(),
        ..AppIdentity::default()
    };
    let found = SystemIndex::read(library, runner).candidates(&app);
    let allowed: HashSet<(SystemLeftoverKind, &str)> =
        found.iter().map(|f| (f.kind, f.path.as_str())).collect();
    let (valid, refused): (Vec<&SystemLeftover>, Vec<&SystemLeftover>) = request
        .items
        .iter()
        .partition(|item| allowed.contains(&(item.kind, item.path.as_str())));
    let mut failed: Vec<String> = refused.iter().map(|i| i.path.clone()).collect();
    if valid.is_empty() {
        return SystemRemovalResult {
            done: Vec::new(),
            failed,
            cancelled: false,
        };
    }
    let valid: Vec<SystemLeftover> = valid.into_iter().cloned().collect();
    let Some(script) = admin_script(&valid, uid) else {
        return refuse_all();
    };
    let prompt = clean_prompt(&request.prompt);
    let mut args: Vec<&str> = ADMIN_SCRIPT_LINES.iter().flat_map(|l| ["-e", l]).collect();
    args.push(&script);
    args.push(&prompt);
    let out = runner.run(runner::OSASCRIPT, &args);
    if out.as_ref().is_some_and(|o| {
        !o.success && (o.stderr.contains("-128") || o.stderr.contains("User canceled"))
    }) {
        return SystemRemovalResult {
            done: Vec::new(),
            failed: all,
            cancelled: true,
        };
    }
    let packages: HashSet<String> = if valid.iter().any(|i| i.kind == SystemLeftoverKind::Receipt) {
        runner::package_ids(runner)
            .into_iter()
            .map(|p| p.to_lowercase())
            .collect()
    } else {
        HashSet::new()
    };
    let mut done = Vec::new();
    for item in valid {
        let gone = match item.kind {
            SystemLeftoverKind::Receipt => !packages.contains(&item.path.to_lowercase()),
            _ => std::fs::symlink_metadata(&item.path).is_err(),
        };
        if gone {
            done.push(item.path);
        } else {
            failed.push(item.path);
        }
    }
    SystemRemovalResult {
        done,
        failed,
        cancelled: false,
    }
}

/// The prompt's text, one line, short enough for the dialog.
fn clean_prompt(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(240)
        .collect();
    let line = line.trim();
    if line.is_empty() {
        "AllClean".into()
    } else {
        line.to_string()
    }
}

/// The person's user id, whose session runs their launch agents.
pub(crate) fn current_uid() -> u32 {
    #[cfg(unix)]
    {
        // SAFETY: getuid has no preconditions and cannot fail.
        unsafe { libc::getuid() }
    }
    #[cfg(not(unix))]
    {
        0
    }
}

/// Stops the person's launch agents among `paths` before they go to the Trash, so they don't
/// keep running. Only plain files directly in `<home>/Library/LaunchAgents` are touched.
/// Returns the ones launchd stopped.
pub(crate) fn unload_agents(
    paths: &[String],
    home: &Path,
    uid: u32,
    runner: &dyn CommandRunner,
) -> Vec<String> {
    let folder = home.join("Library/LaunchAgents");
    let domain = format!("gui/{uid}");
    paths
        .iter()
        .filter(|p| {
            let path = Path::new(p.as_str());
            path.parent() == Some(folder.as_path())
                && fsutil::file_name(path).ends_with(".plist")
                && fsutil::is_regular_file(path)
        })
        .filter(|p| {
            runner
                .run(runner::LAUNCHCTL, &["bootout", &domain, p])
                .is_some_and(|o| o.success)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uninstaller::runner::fake::FakeRunner;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mac-uninstaller-sys-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"data").unwrap();
    }

    fn app(name: &str, id: &str) -> AppIdentity {
        AppIdentity {
            name: name.into(),
            file_stem: name.into(),
            bundle_id: id.into(),
            ..AppIdentity::default()
        }
    }

    fn pkgutil(ids: &[&str]) -> FakeRunner {
        FakeRunner::default().answer("/usr/sbin/pkgutil --pkgs", &ids.join("\n"), "", true)
    }

    /// The system Library of a Mac with Notepad, Notepad Pro, two apps by one vendor and
    /// someone else's things.
    fn library(base: &Path) -> PathBuf {
        let lib = base.join("Library");
        for name in [
            "LaunchDaemons/com.acme.notepad.helper.plist",
            "LaunchDaemons/com.acme.notepad.plist",
            "LaunchDaemons/com.acme.notepadpro.plist",
            "LaunchDaemons/com.other.thing.plist",
            "LaunchAgents/com.acme.notepad.agent.plist",
            "PrivilegedHelperTools/com.acme.notepad.helper",
            "PrivilegedHelperTools/com.acme.notepadpro.helper",
            "Application Support/Notepad/state.db",
            "Application Support/Acme/shared.db",
            "Application Support/Shared/stuff",
            "Application Support/Microsoft/MAU2.0/Microsoft AutoUpdate.app/Contents/Info.plist",
            "Application Support/Paint/Paint Updater.app/Contents/Info.plist",
        ] {
            write(&lib.join(name));
        }
        lib
    }

    fn names(list: &[SystemLeftover], lib: &Path) -> Vec<String> {
        let mut names: Vec<String> = list
            .iter()
            .map(|i| i.path.replace(&*lib.to_string_lossy(), "~"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn finds_daemons_helpers_folders_and_receipts_named_after_the_app() {
        let base = sandbox("find");
        let lib = library(&base);
        let runner = pkgutil(&[
            "com.acme.notepad",
            "com.acme.notepad.pkg",
            "com.acme.notepadpro.pkg",
            "com.apple.pkg.Core",
        ]);
        let index = SystemIndex::read(&lib, &runner);
        let found = find_system_leftovers(
            &index,
            &[
                app("Notepad", "com.acme.notepad"),
                app("Notepad Pro", "com.acme.notepadpro"),
                app("Paint", "com.paint.Paint"),
            ],
        );
        assert_eq!(
            names(&found[0], &lib),
            vec![
                "com.acme.notepad",
                "com.acme.notepad.pkg",
                "~/Application Support/Notepad",
                "~/LaunchAgents/com.acme.notepad.agent.plist",
                "~/LaunchDaemons/com.acme.notepad.helper.plist",
                "~/LaunchDaemons/com.acme.notepad.plist",
                "~/PrivilegedHelperTools/com.acme.notepad.helper",
            ]
        );
        let kind_of = |end: &str| {
            found[0]
                .iter()
                .find(|i| i.path.ends_with(end))
                .unwrap()
                .kind
        };
        assert_eq!(kind_of("notepad.pkg"), SystemLeftoverKind::Receipt);
        assert_eq!(kind_of("Support/Notepad"), SystemLeftoverKind::AppSupport);
        assert_eq!(kind_of("agent.plist"), SystemLeftoverKind::LaunchAgent);
        assert!(
            found[0]
                .iter()
                .any(|i| i.path.ends_with("Notepad") && i.size > 0)
        );
        // A folder holding another app (an updater) is never offered.
        assert!(names(&found[2], &lib).is_empty(), "{:?}", found[2]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_vendor_folder_two_installed_apps_share_is_never_offered() {
        let base = sandbox("vendor");
        let lib = library(&base);
        let runner = pkgutil(&[]);
        let index = SystemIndex::read(&lib, &runner);
        let alone = find_system_leftovers(&index, &[app("Notepad", "com.acme.notepad")]);
        assert!(
            alone[0]
                .iter()
                .any(|i| i.path.ends_with("Application Support/Acme"))
        );
        let two = find_system_leftovers(
            &index,
            &[
                app("Notepad", "com.acme.notepad"),
                app("Sketch", "com.acme.sketch"),
            ],
        );
        assert!(
            !two[0].iter().any(|i| i.path.ends_with("Acme")),
            "{:?}",
            two[0]
        );
        assert!(
            !two[1].iter().any(|i| i.path.ends_with("Acme")),
            "{:?}",
            two[1]
        );
        // A vendor many apps share is never a key.
        let ms = find_system_leftovers(&index, &[app("Word", "com.microsoft.Word")]);
        assert!(ms[0].is_empty(), "{:?}", ms[0]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_receipt_or_daemon_two_apps_claim_is_left_out() {
        let base = sandbox("claims");
        let lib = library(&base);
        let runner = pkgutil(&["com.acme.notepad.helper.pkg"]);
        let index = SystemIndex::read(&lib, &runner);
        let found = find_system_leftovers(
            &index,
            &[
                app("Notepad", "com.acme.notepad"),
                app("Notepad Helper", "com.acme.notepad.helper"),
            ],
        );
        assert!(
            !found[0].iter().any(|i| i.path.contains("notepad.helper")),
            "{:?}",
            found[0]
        );
        assert!(found[1].is_empty(), "{:?}", found[1]);
        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn links_in_the_system_library_are_never_offered() {
        let base = sandbox("links");
        let lib = base.join("Library");
        let elsewhere = base.join("elsewhere");
        write(&elsewhere.join("com.acme.notepad.plist"));
        fs::create_dir_all(lib.join("LaunchDaemons")).unwrap();
        fs::create_dir_all(lib.join("Application Support")).unwrap();
        std::os::unix::fs::symlink(
            elsewhere.join("com.acme.notepad.plist"),
            lib.join("LaunchDaemons/com.acme.notepad.plist"),
        )
        .unwrap();
        std::os::unix::fs::symlink(&elsewhere, lib.join("Application Support/Notepad")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, lib.join("PrivilegedHelperTools")).unwrap();
        let index = SystemIndex::read(&lib, &pkgutil(&[]));
        let found = find_system_leftovers(&index, &[app("Notepad", "com.acme.notepad")]);
        assert!(found[0].is_empty(), "{:?}", found[0]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn the_admin_command_quotes_every_path() {
        let items = vec![
            SystemLeftover {
                kind: SystemLeftoverKind::AppSupport,
                path: "/Library/Application Support/It's $(here)".into(),
                size: 0,
            },
            SystemLeftover {
                kind: SystemLeftoverKind::LaunchDaemon,
                path: "/Library/LaunchDaemons/com.acme.app.plist".into(),
                size: 0,
            },
            SystemLeftover {
                kind: SystemLeftoverKind::Receipt,
                path: "com.acme.app.pkg".into(),
                size: 0,
            },
        ];
        let script = admin_script(&items, 501).unwrap();
        assert_eq!(
            script,
            "/bin/launchctl bootout system '/Library/LaunchDaemons/com.acme.app.plist' 2>/dev/null; /bin/rm -f '/Library/LaunchDaemons/com.acme.app.plist'\n\
             /bin/rm -rf '/Library/Application Support/It'\\''s $(here)'\n\
             /usr/sbin/pkgutil --forget 'com.acme.app.pkg' >/dev/null 2>&1\n\
             true"
        );
        let newline = SystemLeftover {
            kind: SystemLeftoverKind::HelperTool,
            path: "/Library/PrivilegedHelperTools/x\nrm -rf /".into(),
            size: 0,
        };
        assert_eq!(admin_script(&[newline], 501), None);
    }

    #[test]
    fn removes_only_items_it_finds_itself_behind_one_prompt() {
        let base = sandbox("remove");
        let lib = library(&base);
        let daemon = lib.join("LaunchDaemons/com.acme.notepad.plist");
        let request = SystemRemovalRequest {
            name: "Notepad".into(),
            file_stem: "Notepad".into(),
            bundle_id: "com.acme.notepad".into(),
            items: vec![
                SystemLeftover {
                    kind: SystemLeftoverKind::LaunchDaemon,
                    path: daemon.to_string_lossy().into_owned(),
                    size: 0,
                },
                // Not the app's: refused without being put in the command.
                SystemLeftover {
                    kind: SystemLeftoverKind::LaunchDaemon,
                    path: lib
                        .join("LaunchDaemons/com.other.thing.plist")
                        .to_string_lossy()
                        .into_owned(),
                    size: 0,
                },
                SystemLeftover {
                    kind: SystemLeftoverKind::AppSupport,
                    path: "/".into(),
                    size: 0,
                },
            ],
            prompt: "Remove Notepad's files.\nNow".into(),
            system_root: None,
        };
        let runner = pkgutil(&[]);
        let result = remove(&request, &lib, 501, &runner);
        let calls = runner.calls_to("/usr/bin/osascript");
        assert_eq!(calls.len(), 1, "{calls:?}");
        let args = &calls[0];
        assert_eq!(
            args[..6].join(" "),
            "-e on run argv -e do shell script (item 1 of argv) with prompt (item 2 of argv) \
             with administrator privileges -e end run"
        );
        let script = &args[6];
        assert!(
            script.contains(&format!("'{}'", daemon.display())),
            "{script}"
        );
        assert!(!script.contains("com.other.thing"), "{script}");
        assert!(!script.contains("rm -rf '/'"), "{script}");
        assert_eq!(args[7], "Remove Notepad's files. Now");
        // The fake ran nothing, so the daemon is still there.
        assert!(result.done.is_empty());
        assert_eq!(result.failed.len(), 3, "{result:?}");
        assert!(!result.cancelled);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_closed_password_prompt_removes_nothing() {
        let base = sandbox("cancel");
        let lib = library(&base);
        let daemon = lib.join("LaunchDaemons/com.acme.notepad.plist");
        let request = SystemRemovalRequest {
            name: "Notepad".into(),
            file_stem: "Notepad".into(),
            bundle_id: "com.acme.notepad".into(),
            items: vec![SystemLeftover {
                kind: SystemLeftoverKind::LaunchDaemon,
                path: daemon.to_string_lossy().into_owned(),
                size: 0,
            }],
            prompt: String::new(),
            system_root: None,
        };
        // Any osascript call answers "User canceled", whatever its arguments.
        struct Cancelling;
        impl CommandRunner for Cancelling {
            fn run(&self, program: &str, _args: &[&str]) -> Option<runner::Output> {
                Some(runner::Output {
                    success: false,
                    stdout: String::new(),
                    stderr: if program.ends_with("osascript") {
                        "execution error: User canceled. (-128)".into()
                    } else {
                        String::new()
                    },
                })
            }
        }
        let result = remove(&request, &lib, 501, &Cancelling);
        assert!(result.cancelled);
        assert!(result.done.is_empty());
        assert!(daemon.exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_removed_item_counts_as_done() {
        let base = sandbox("done");
        let lib = library(&base);
        let helper = lib.join("PrivilegedHelperTools/com.acme.notepad.helper");
        let request = SystemRemovalRequest {
            name: "Notepad".into(),
            file_stem: "Notepad".into(),
            bundle_id: "com.acme.notepad".into(),
            items: vec![
                SystemLeftover {
                    kind: SystemLeftoverKind::HelperTool,
                    path: helper.to_string_lossy().into_owned(),
                    size: 0,
                },
                SystemLeftover {
                    kind: SystemLeftoverKind::Receipt,
                    path: "com.acme.notepad.pkg".into(),
                    size: 0,
                },
            ],
            prompt: "x".into(),
            system_root: None,
        };
        // Stands in for the prompt: removes the helper as root would, and forgets the receipt.
        struct Root<'a>(&'a Path, std::sync::atomic::AtomicBool);
        impl CommandRunner for Root<'_> {
            fn run(&self, program: &str, _args: &[&str]) -> Option<runner::Output> {
                use std::sync::atomic::Ordering;
                let mut out = runner::Output {
                    success: true,
                    ..runner::Output::default()
                };
                if program.ends_with("osascript") {
                    fs::remove_file(self.0).unwrap();
                    self.1.store(true, Ordering::SeqCst);
                } else if !self.1.load(Ordering::SeqCst) {
                    out.stdout = "com.acme.notepad.pkg\n".into();
                }
                Some(out)
            }
        }
        let runner = Root(&helper, std::sync::atomic::AtomicBool::new(false));
        let result = remove(&request, &lib, 501, &runner);
        let mut done = result.done.clone();
        done.sort();
        assert_eq!(
            done,
            vec![
                helper.to_string_lossy().into_owned(),
                "com.acme.notepad.pkg".to_string()
            ]
        );
        assert!(result.failed.is_empty(), "{result:?}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn only_the_persons_own_launch_agents_are_stopped() {
        let base = sandbox("agents");
        let home = base.join("home");
        let agents = home.join("Library/LaunchAgents");
        let mine = agents.join("com.acme.notepad.plist");
        write(&mine);
        write(&base.join("Library/LaunchAgents/com.acme.notepad.plist"));
        let runner = FakeRunner::default().answer(
            &format!("/bin/launchctl bootout gui/501 {}", mine.display()),
            "",
            "",
            true,
        );
        let unloaded = unload_agents(
            &[
                mine.to_string_lossy().into_owned(),
                base.join("Library/LaunchAgents/com.acme.notepad.plist")
                    .to_string_lossy()
                    .into_owned(),
                agents.join("missing.plist").to_string_lossy().into_owned(),
            ],
            &home,
            501,
            &runner,
        );
        assert_eq!(unloaded, vec![mine.to_string_lossy().into_owned()]);
        assert_eq!(runner.calls_to("/bin/launchctl").len(), 1);
        let _ = fs::remove_dir_all(&base);
    }
}
