//! Programs on Linux, found by their launchers and sorted by how they were installed:
//! Flatpak (for the person or for everyone), Snap, AppImage, or the distro's packages.
//!
//! Everything is read under [`Roots`], and every command goes through a [`Runner`], so the
//! sorting and the removal are tested with folders and answers made up in the test.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::run::Runner;
use super::{
    Program, ProgramKind, ProgramScope, Removal, UninstallOutcome, UninstallRequest,
    UninstallResult, still_listed,
};
use crate::fsutil;
use crate::model::{TrashRequest, TrashTarget};
use crate::startup::xdg::{desktop_keys, exec_program};

/// Where the system and the person's home folder are: `/` and `~` outside tests.
pub(crate) struct Roots {
    pub home: PathBuf,
    pub root: PathBuf,
}

impl Roots {
    fn system(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    pub(crate) fn flatpak_apps(&self, scope: ProgramScope) -> PathBuf {
        match scope {
            ProgramScope::User => self.home.join(".local/share/flatpak/app"),
            ProgramScope::System => self.system("var/lib/flatpak/app"),
        }
    }

    fn flatpak_launchers(&self, scope: ProgramScope) -> PathBuf {
        match scope {
            ProgramScope::User => self
                .home
                .join(".local/share/flatpak/exports/share/applications"),
            ProgramScope::System => self.system("var/lib/flatpak/exports/share/applications"),
        }
    }

    /// A command is there when its program is in one of the system's usual folders.
    fn has_command(&self, name: &str) -> bool {
        ["usr/bin", "bin", "usr/local/bin", "snap/bin"]
            .iter()
            .any(|dir| self.system(dir).join(name).is_file())
    }
}

/// What a launcher says about its app.
struct Launcher {
    path: PathBuf,
    stem: String,
    name: String,
    program: Option<String>,
    icon: Option<String>,
    /// Not shown in menus: `NoDisplay`, `Hidden`, or not an application.
    hidden: bool,
}

fn read_launcher(path: &Path) -> Option<Launcher> {
    if !std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let keys = desktop_keys(&text);
    let get = |key: &str| keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let is_true = |key: &str| get(key).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let stem = fsutil::file_name(path)
        .trim_end_matches(".desktop")
        .to_string();
    Some(Launcher {
        name: get("Name")
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| stem.clone()),
        program: get("Exec").and_then(|e| exec_program(&e)),
        icon: get("Icon"),
        hidden: is_true("NoDisplay")
            || is_true("Hidden")
            || get("Type").is_some_and(|t| t != "Application"),
        path: path.to_path_buf(),
        stem,
    })
}

fn launchers_in(dir: &Path) -> Vec<Launcher> {
    let mut list: Vec<Launcher> = fsutil::children(dir)
        .iter()
        .filter(|p| fsutil::extension(p) == "desktop")
        .filter_map(|p| read_launcher(p))
        .collect();
    list.sort_by(|a, b| a.path.cmp(&b.path));
    list
}

/// A Flatpak app id: reverse-domain, with only the characters Flatpak allows.
pub(crate) fn is_flatpak_id(id: &str) -> bool {
    id.split('.').count() >= 3
        && !id.starts_with('.')
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// A Snap name: lowercase letters, digits and dashes.
pub(crate) fn is_snap_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Every program found, sorted by name. `icon_for` finds a launcher's picture.
pub(crate) fn programs(roots: &Roots, icon_for: &dyn Fn(&str) -> Option<String>) -> Vec<Program> {
    let mut list = Vec::new();
    for scope in [ProgramScope::User, ProgramScope::System] {
        list.extend(flatpaks(roots, scope, icon_for));
    }
    list.extend(snaps(roots, icon_for));
    list.extend(appimages(roots, icon_for));
    list.extend(packages(roots, icon_for));
    list.sort_by_key(|p| p.name.to_lowercase());
    list
}

fn icon_of(launcher: &Launcher, icon_for: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    launcher
        .icon
        .as_deref()
        .and_then(icon_for)
        .or_else(|| icon_for(&launcher.stem))
}

fn flatpaks(
    roots: &Roots,
    scope: ProgramScope,
    icon_for: &dyn Fn(&str) -> Option<String>,
) -> Vec<Program> {
    let apps = roots.flatpak_apps(scope);
    let launchers = roots.flatpak_launchers(scope);
    let can_run = roots.has_command("flatpak");
    fsutil::children(&apps)
        .into_iter()
        .filter(|dir| fsutil::is_real_dir(dir))
        .filter_map(|dir| {
            let id = fsutil::file_name(&dir);
            if !is_flatpak_id(&id) {
                return None;
            }
            let launcher = read_launcher(&launchers.join(format!("{id}.desktop")))?;
            if launcher.hidden {
                return None;
            }
            Some(Program {
                id: format!("flatpak:{}:{id}", scope_word(scope)),
                name: launcher.name.clone(),
                publisher: None,
                version: None,
                size: fsutil::measure(&dir).0,
                icon: icon_of(&launcher, icon_for),
                kind: ProgramKind::Flatpak,
                scope,
                location: Some(dir.to_string_lossy().into_owned()),
                launcher: Some(launcher.path.to_string_lossy().into_owned()),
                package_id: Some(id),
                removal: if can_run {
                    Removal::Uninstaller
                } else {
                    Removal::Terminal
                },
            })
        })
        .collect()
}

fn scope_word(scope: ProgramScope) -> &'static str {
    match scope {
        ProgramScope::User => "user",
        ProgramScope::System => "system",
    }
}

/// One program per snap, named by its first launcher (`<snap>_<app>.desktop`).
fn snaps(roots: &Roots, icon_for: &dyn Fn(&str) -> Option<String>) -> Vec<Program> {
    let mut by_snap: BTreeMap<String, Launcher> = BTreeMap::new();
    for launcher in launchers_in(&roots.system("var/lib/snapd/desktop/applications")) {
        let Some((snap, _)) = launcher.stem.split_once('_') else {
            continue;
        };
        if launcher.hidden || !is_snap_name(snap) {
            continue;
        }
        // The launcher named after the snap itself (`vlc_vlc`) names it best.
        if launcher.stem == format!("{snap}_{snap}") {
            by_snap.insert(snap.to_string(), launcher);
        } else {
            by_snap.entry(snap.to_string()).or_insert(launcher);
        }
    }
    let can_run = roots.has_command("snap");
    by_snap
        .into_iter()
        .map(|(snap, launcher)| Program {
            id: format!("snap:{snap}"),
            name: launcher.name.clone(),
            publisher: None,
            version: None,
            size: snap_size(roots, &snap),
            icon: icon_of(&launcher, icon_for),
            kind: ProgramKind::Snap,
            scope: ProgramScope::System,
            location: Some(
                roots
                    .system("snap")
                    .join(&snap)
                    .to_string_lossy()
                    .into_owned(),
            ),
            launcher: Some(launcher.path.to_string_lossy().into_owned()),
            package_id: Some(snap),
            removal: if can_run {
                Removal::Uninstaller
            } else {
                Removal::Terminal
            },
        })
        .collect()
}

/// The `.snap` files kept for a snap, one per revision.
fn snap_size(roots: &Roots, snap: &str) -> u64 {
    let prefix = format!("{snap}_");
    fsutil::children(&roots.system("var/lib/snapd/snaps"))
        .iter()
        .filter(|p| {
            let name = fsutil::file_name(p);
            name.starts_with(&prefix) && name.ends_with(".snap")
        })
        .map(|p| fsutil::measure(p).0)
        .sum()
}

/// A regular AppImage file inside the home folder.
fn is_appimage(path: &Path, home: &Path) -> bool {
    path.is_absolute()
        && path.starts_with(home)
        && fsutil::file_name(path)
            .to_lowercase()
            .ends_with(".appimage")
        && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

/// AppImages with a launcher of the person's, and the ones kept in `~/Applications` alone.
fn appimages(roots: &Roots, icon_for: &dyn Fn(&str) -> Option<String>) -> Vec<Program> {
    let home = &roots.home;
    let mut found: BTreeMap<PathBuf, Option<Launcher>> = BTreeMap::new();
    for launcher in launchers_in(&home.join(".local/share/applications")) {
        let Some(file) = launcher.program.as_deref().map(PathBuf::from) else {
            continue;
        };
        if is_appimage(&file, home) {
            found.entry(file).or_insert(Some(launcher));
        }
    }
    for file in fsutil::children(&home.join("Applications")) {
        if is_appimage(&file, home) {
            found.entry(file).or_insert(None);
        }
    }
    found
        .into_iter()
        .map(|(file, launcher)| {
            let file_name = fsutil::file_name(&file);
            let name = launcher
                .as_ref()
                .map(|l| l.name.clone())
                .or_else(|| crate::orphans::appimage_name(&file_name))
                .unwrap_or(file_name);
            Program {
                id: format!("appimage:{}", file.to_string_lossy()),
                name,
                publisher: None,
                version: None,
                size: fsutil::measure(&file).0,
                icon: launcher.as_ref().and_then(|l| icon_of(l, icon_for)),
                kind: ProgramKind::AppImage,
                scope: ProgramScope::User,
                location: Some(file.to_string_lossy().into_owned()),
                launcher: launcher.map(|l| l.path.to_string_lossy().into_owned()),
                package_id: None,
                removal: Removal::Files,
            }
        })
        .collect()
}

/// Launchers the system's packages put in the menu.
fn packages(roots: &Roots, icon_for: &dyn Fn(&str) -> Option<String>) -> Vec<Program> {
    ["usr/share/applications", "usr/local/share/applications"]
        .iter()
        .flat_map(|dir| launchers_in(&roots.system(dir)))
        .filter(|l| !l.hidden)
        .map(|launcher| Program {
            id: format!("package:{}", launcher.path.to_string_lossy()),
            name: launcher.name.clone(),
            publisher: None,
            version: None,
            size: 0,
            icon: icon_of(&launcher, icon_for),
            kind: ProgramKind::Package,
            scope: ProgramScope::System,
            location: None,
            launcher: Some(launcher.path.to_string_lossy().into_owned()),
            package_id: None,
            removal: Removal::Terminal,
        })
        .collect()
}

/// Removes the program with this id, as it is listed now.
pub(crate) fn uninstall(
    roots: &Roots,
    request: &UninstallRequest,
    runner: &dyn Runner,
) -> UninstallResult {
    let listing = programs(roots, &|_| None);
    let Some(program) = listing.into_iter().find(|p| p.id == request.id) else {
        return UninstallResult::default();
    };
    let mut result = match program.kind {
        ProgramKind::Flatpak => remove_flatpak(&program, runner),
        ProgramKind::Snap => remove_snap(&program, runner),
        ProgramKind::AppImage => remove_appimage(&program, request, roots),
        ProgramKind::Package => package_command(&program, roots, runner),
        ProgramKind::Windows => UninstallResult::default(),
    };
    result.still_installed = still_listed(&program, &programs(roots, &|_| None));
    result
}

fn flatpak_command(program: &Program) -> Option<(String, String)> {
    let id = program.package_id.clone().filter(|id| is_flatpak_id(id))?;
    let flag = match program.scope {
        ProgramScope::User => "--user",
        ProgramScope::System => "--system",
    };
    Some((flag.to_string(), id))
}

/// `flatpak uninstall`. For everyone's apps, Flatpak asks for the password itself.
fn remove_flatpak(program: &Program, runner: &dyn Runner) -> UninstallResult {
    let Some((flag, id)) = flatpak_command(program) else {
        return UninstallResult::default();
    };
    let command = Some(format!("flatpak uninstall {flag} {id}"));
    if program.removal != Removal::Uninstaller {
        return terminal(command);
    }
    match runner.run("flatpak", &["uninstall", &flag, "--noninteractive", &id]) {
        Some(out) if out.success => finished(),
        _ => UninstallResult {
            outcome: UninstallOutcome::Failed,
            command,
            ..UninstallResult::default()
        },
    }
}

/// `snap remove`. snapd asks for the password through the system when it can; when it
/// can't, the person gets the command to type.
fn remove_snap(program: &Program, runner: &dyn Runner) -> UninstallResult {
    let Some(snap) = program.package_id.clone().filter(|s| is_snap_name(s)) else {
        return UninstallResult::default();
    };
    let command = Some(format!("sudo snap remove {snap}"));
    if program.removal != Removal::Uninstaller {
        return terminal(command);
    }
    match runner.run("snap", &["remove", &snap]) {
        Some(out) if out.success => finished(),
        _ => terminal(command),
    }
}

/// The AppImage and its launcher go like cleaned items, through the guard.
fn remove_appimage(
    program: &Program,
    request: &UninstallRequest,
    roots: &Roots,
) -> UninstallResult {
    let Some(file) = program.location.clone() else {
        return UninstallResult::default();
    };
    let items = std::iter::once(file.clone())
        .chain(program.launcher.clone())
        .map(|path| TrashTarget {
            path,
            ..TrashTarget::default()
        })
        .collect();
    let moved = crate::move_to_trash(&TrashRequest {
        items,
        rules: request.rules.clone(),
        permanent: request.permanent,
        home: Some(roots.home.to_string_lossy().into_owned()),
        ..TrashRequest::default()
    });
    if moved.done.contains(&file) || moved.missing.contains(&file) {
        finished()
    } else {
        UninstallResult {
            outcome: UninstallOutcome::Failed,
            ..UninstallResult::default()
        }
    }
}

/// The command that removes the package owning the launcher. Package managers are never
/// run as root from here: the person types it, and sees what else it would take with it.
fn package_command(program: &Program, roots: &Roots, runner: &dyn Runner) -> UninstallResult {
    let Some(launcher) = program.launcher.as_deref() else {
        return UninstallResult::default();
    };
    match owner_command(launcher, roots, runner) {
        Some(command) => terminal(Some(command)),
        None => UninstallResult {
            outcome: UninstallOutcome::Failed,
            ..UninstallResult::default()
        },
    }
}

/// Asks dpkg, rpm or pacman which package put the file there.
pub(crate) fn owner_command(file: &str, roots: &Roots, runner: &dyn Runner) -> Option<String> {
    if let Some(out) = runner.run("dpkg", &["-S", file]).filter(|o| o.success) {
        return dpkg_owner(&out.stdout).map(|pkg| format!("sudo apt remove {pkg}"));
    }
    if let Some(out) = runner
        .run("rpm", &["-qf", "--queryformat", "%{NAME}\\n", file])
        .filter(|o| o.success)
    {
        let pkg = first_package(&out.stdout)?;
        let tool = if roots.has_command("dnf") {
            "dnf remove"
        } else if roots.has_command("zypper") {
            "zypper remove"
        } else {
            "rpm -e"
        };
        return Some(format!("sudo {tool} {pkg}"));
    }
    if let Some(out) = runner.run("pacman", &["-Qqo", file]).filter(|o| o.success) {
        return first_package(&out.stdout).map(|pkg| format!("sudo pacman -R {pkg}"));
    }
    None
}

/// `dpkg -S` prints `pkg[:arch][, other]: /path`.
fn dpkg_owner(stdout: &str) -> Option<String> {
    let line = stdout.lines().next()?;
    let (packages, path) = line.split_once(": ")?;
    if !path.starts_with('/') {
        return None;
    }
    let first = packages.split(',').next()?.trim();
    let name = first.split(':').next()?;
    is_package_name(name).then(|| name.to_string())
}

fn first_package(stdout: &str) -> Option<String> {
    let name = stdout.lines().next()?.trim();
    is_package_name(name).then(|| name.to_string())
}

/// What package names are made of in Debian, Fedora and Arch. Anything else is not used in
/// a command that is shown to be typed.
fn is_package_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_'))
}

fn finished() -> UninstallResult {
    UninstallResult {
        outcome: UninstallOutcome::Finished,
        ..UninstallResult::default()
    }
}

fn terminal(command: Option<String>) -> UninstallResult {
    UninstallResult {
        outcome: UninstallOutcome::Terminal,
        command,
        ..UninstallResult::default()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::programs::run::Output;
    use std::cell::RefCell;
    use std::fs;

    pub(crate) fn sandbox(name: &str) -> Roots {
        let base = std::env::temp_dir().join(format!(
            "win-linux-uninstaller-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let roots = Roots {
            home: base.join("home/a"),
            root: base.join("root"),
        };
        fs::create_dir_all(&roots.home).unwrap();
        fs::create_dir_all(&roots.root).unwrap();
        roots
    }

    pub(crate) fn cleanup(roots: &Roots) {
        let _ = fs::remove_dir_all(roots.root.parent().unwrap());
    }

    pub(crate) fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub(crate) fn launcher(name: &str, exec: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nName={name}\nExec={exec}\n")
    }

    /// Answers made up in the test, and the commands that were asked for.
    #[derive(Default)]
    pub(crate) struct FakeRunner {
        pub answers: Vec<(&'static str, Output)>,
        pub calls: RefCell<Vec<String>>,
    }

    impl Runner for FakeRunner {
        fn run(&self, program: &str, args: &[&str]) -> Option<Output> {
            let call = format!("{program} {}", args.join(" "));
            self.calls.borrow_mut().push(call.clone());
            self.answers
                .iter()
                .find(|(start, _)| call.starts_with(start))
                .map(|(_, out)| out.clone())
        }
    }

    fn ok(stdout: &str) -> Output {
        Output {
            success: true,
            stdout: stdout.into(),
        }
    }

    fn failed() -> Output {
        Output::default()
    }

    /// A system with one app of each kind, and a hidden launcher.
    fn system(name: &str) -> Roots {
        let roots = sandbox(name);
        let (home, root) = (&roots.home, &roots.root);
        write(&root.join("usr/bin/flatpak"), "");
        write(&root.join("usr/bin/snap"), "");
        write(
            &root.join("var/lib/flatpak/app/org.gimp.GIMP/current/files/bin/gimp"),
            "binary",
        );
        write(
            &root.join("var/lib/flatpak/exports/share/applications/org.gimp.GIMP.desktop"),
            &launcher("GIMP", "/usr/bin/flatpak run org.gimp.GIMP"),
        );
        write(
            &home.join(".local/share/flatpak/app/com.spotify.Client/x"),
            "binary",
        );
        write(
            &home
                .join(".local/share/flatpak/exports/share/applications/com.spotify.Client.desktop"),
            &launcher("Spotify", "flatpak run com.spotify.Client"),
        );
        // A runtime-like folder without a launcher is not an app to list.
        fs::create_dir_all(root.join("var/lib/flatpak/app/org.example.NoLauncher")).unwrap();
        write(
            &root.join("var/lib/snapd/desktop/applications/vlc_vlc.desktop"),
            &launcher("VLC", "/snap/bin/vlc"),
        );
        write(
            &root.join("var/lib/snapd/desktop/applications/vlc_other.desktop"),
            &launcher("VLC other", "/snap/bin/vlc.other"),
        );
        write(&root.join("var/lib/snapd/snaps/vlc_3777.snap"), "snapfile");
        write(&home.join("Applications/Obsidian-1.5.3.AppImage"), "elf");
        write(
            &home.join(".local/share/applications/obsidian.desktop"),
            &launcher(
                "Obsidian",
                &format!(
                    "\"{}\" %U",
                    home.join("Applications/Obsidian-1.5.3.AppImage").display()
                ),
            ),
        );
        write(
            &home.join("Applications/LM-Studio-0.3.5-x64.AppImage"),
            "elf",
        );
        // A launcher of the person's that is not an AppImage is not listed.
        write(
            &home.join(".local/share/applications/steam-game.desktop"),
            &launcher("Game", "steam steam://rungameid/1"),
        );
        write(
            &root.join("usr/share/applications/firefox.desktop"),
            &launcher("Firefox", "firefox %u"),
        );
        write(
            &root.join("usr/share/applications/hidden.desktop"),
            "[Desktop Entry]\nName=Hidden\nExec=h\nNoDisplay=true\n",
        );
        roots
    }

    fn summary(list: &[Program]) -> Vec<(String, ProgramKind, ProgramScope, Removal)> {
        list.iter()
            .map(|p| (p.name.clone(), p.kind, p.scope, p.removal))
            .collect()
    }

    #[test]
    fn launchers_are_sorted_by_how_their_apps_were_installed() {
        let roots = system("classify");
        let list = programs(&roots, &|_| None);
        assert_eq!(
            summary(&list),
            vec![
                (
                    "Firefox".into(),
                    ProgramKind::Package,
                    ProgramScope::System,
                    Removal::Terminal
                ),
                (
                    "GIMP".into(),
                    ProgramKind::Flatpak,
                    ProgramScope::System,
                    Removal::Uninstaller
                ),
                (
                    "LM-Studio".into(),
                    ProgramKind::AppImage,
                    ProgramScope::User,
                    Removal::Files
                ),
                (
                    "Obsidian".into(),
                    ProgramKind::AppImage,
                    ProgramScope::User,
                    Removal::Files
                ),
                (
                    "Spotify".into(),
                    ProgramKind::Flatpak,
                    ProgramScope::User,
                    Removal::Uninstaller
                ),
                (
                    "VLC".into(),
                    ProgramKind::Snap,
                    ProgramScope::System,
                    Removal::Uninstaller
                ),
            ]
        );
        let gimp = list.iter().find(|p| p.name == "GIMP").unwrap();
        assert_eq!(gimp.id, "flatpak:system:org.gimp.GIMP");
        assert_eq!(gimp.package_id.as_deref(), Some("org.gimp.GIMP"));
        assert!(gimp.size > 0);
        let vlc = list.iter().find(|p| p.name == "VLC").unwrap();
        assert_eq!(vlc.package_id.as_deref(), Some("vlc"));
        assert!(vlc.size > 0);
        let obsidian = list.iter().find(|p| p.name == "Obsidian").unwrap();
        assert!(
            obsidian
                .launcher
                .as_deref()
                .unwrap()
                .ends_with("obsidian.desktop")
        );
        cleanup(&roots);
    }

    #[test]
    fn without_the_command_the_person_gets_it_to_type() {
        let roots = system("nocommand");
        fs::remove_file(roots.root.join("usr/bin/flatpak")).unwrap();
        fs::remove_file(roots.root.join("usr/bin/snap")).unwrap();
        let list = programs(&roots, &|_| None);
        assert!(
            list.iter()
                .filter(|p| matches!(p.kind, ProgramKind::Flatpak | ProgramKind::Snap))
                .all(|p| p.removal == Removal::Terminal)
        );
        let runner = FakeRunner::default();
        let result = uninstall(
            &roots,
            &UninstallRequest {
                id: "flatpak:system:org.gimp.GIMP".into(),
                ..UninstallRequest::default()
            },
            &runner,
        );
        assert_eq!(result.outcome, UninstallOutcome::Terminal);
        assert_eq!(
            result.command.as_deref(),
            Some("flatpak uninstall --system org.gimp.GIMP")
        );
        assert!(runner.calls.borrow().is_empty());
        cleanup(&roots);
    }

    #[test]
    fn flatpak_and_snap_are_removed_with_their_own_commands() {
        let roots = system("remove");
        let runner = FakeRunner {
            answers: vec![("flatpak uninstall", ok("")), ("snap remove", failed())],
            ..FakeRunner::default()
        };
        let request = |id: &str| UninstallRequest {
            id: id.into(),
            ..UninstallRequest::default()
        };
        let spotify = uninstall(&roots, &request("flatpak:user:com.spotify.Client"), &runner);
        assert_eq!(spotify.outcome, UninstallOutcome::Finished);
        // The fake runner removed nothing, so it is still listed.
        assert!(spotify.still_installed);
        let snap = uninstall(&roots, &request("snap:vlc"), &runner);
        assert_eq!(snap.outcome, UninstallOutcome::Terminal);
        assert_eq!(snap.command.as_deref(), Some("sudo snap remove vlc"));
        assert_eq!(
            *runner.calls.borrow(),
            vec![
                "flatpak uninstall --user --noninteractive com.spotify.Client",
                "snap remove vlc"
            ]
        );
        let gone = uninstall(&roots, &request("flatpak:user:org.not.There"), &runner);
        assert_eq!(gone.outcome, UninstallOutcome::NotFound);
        cleanup(&roots);
    }

    #[test]
    fn packages_are_never_removed_only_named() {
        let roots = system("packages");
        let launcher = roots.root.join("usr/share/applications/firefox.desktop");
        let id = format!("package:{}", launcher.display());
        let request = UninstallRequest {
            id,
            ..UninstallRequest::default()
        };
        let dpkg = FakeRunner {
            answers: vec![(
                "dpkg -S",
                ok("firefox-esr:amd64, other: /usr/share/applications/firefox.desktop\n"),
            )],
            ..FakeRunner::default()
        };
        let result = uninstall(&roots, &request, &dpkg);
        assert_eq!(result.outcome, UninstallOutcome::Terminal);
        assert_eq!(
            result.command.as_deref(),
            Some("sudo apt remove firefox-esr")
        );
        assert!(result.still_installed);
        assert!(dpkg.calls.borrow().iter().all(|c| c.starts_with("dpkg -S")));

        write(&roots.root.join("usr/bin/dnf"), "");
        let rpm = FakeRunner {
            answers: vec![("rpm -qf", ok("firefox\n"))],
            ..FakeRunner::default()
        };
        assert_eq!(
            uninstall(&roots, &request, &rpm).command.as_deref(),
            Some("sudo dnf remove firefox")
        );

        // An answer that could smuggle anything into the shown command is not used.
        let odd = FakeRunner {
            answers: vec![(
                "dpkg -S",
                ok("foo; rm -rf ~: /usr/share/applications/firefox.desktop\n"),
            )],
            ..FakeRunner::default()
        };
        let result = uninstall(&roots, &request, &odd);
        assert_eq!(result.outcome, UninstallOutcome::Failed);
        assert_eq!(result.command, None);
        cleanup(&roots);
    }

    #[test]
    fn an_appimage_goes_with_its_launcher_through_the_guard() {
        let roots = system("appimage");
        let file = roots.home.join("Applications/Obsidian-1.5.3.AppImage");
        let launcher = roots
            .home
            .join(".local/share/applications/obsidian.desktop");
        let result = uninstall(
            &roots,
            &UninstallRequest {
                id: format!("appimage:{}", file.display()),
                permanent: true,
                ..UninstallRequest::default()
            },
            &FakeRunner::default(),
        );
        assert_eq!(result.outcome, UninstallOutcome::Finished);
        assert!(!result.still_installed);
        assert!(!file.exists() && !launcher.exists());
        cleanup(&roots);
    }

    #[test]
    fn an_appimage_on_the_never_delete_list_stays() {
        let roots = system("protected");
        let file = roots.home.join("Applications/LM-Studio-0.3.5-x64.AppImage");
        let result = uninstall(
            &roots,
            &UninstallRequest {
                id: format!("appimage:{}", file.display()),
                permanent: true,
                rules: vec![crate::model::Rule {
                    kind: crate::model::RuleKind::Path,
                    value: roots
                        .home
                        .join("Applications")
                        .to_string_lossy()
                        .into_owned(),
                    note: String::new(),
                }],
                ..UninstallRequest::default()
            },
            &FakeRunner::default(),
        );
        assert_eq!(result.outcome, UninstallOutcome::Failed);
        assert!(file.exists());
        cleanup(&roots);
    }

    #[cfg(unix)]
    #[test]
    fn linked_appimages_and_launchers_are_not_listed() {
        let roots = sandbox("links");
        let outside = roots.root.join("elsewhere.AppImage");
        write(&outside, "elf");
        fs::create_dir_all(roots.home.join("Applications")).unwrap();
        std::os::unix::fs::symlink(&outside, roots.home.join("Applications/Linked.AppImage"))
            .unwrap();
        write(
            &roots.home.join(".local/share/applications/out.desktop"),
            &launcher("Out", &outside.to_string_lossy()),
        );
        assert!(programs(&roots, &|_| None).is_empty());
        cleanup(&roots);
    }

    #[test]
    fn ids_and_names_are_checked() {
        assert!(is_flatpak_id("org.gimp.GIMP"));
        assert!(!is_flatpak_id("gimp"));
        assert!(!is_flatpak_id("org..x.y"));
        assert!(!is_flatpak_id("org.x.y;rm"));
        assert!(is_snap_name("vlc"));
        assert!(!is_snap_name("-vlc"));
        assert!(!is_snap_name("VLC"));
        assert_eq!(
            dpkg_owner("libreoffice-writer: /usr/share/x\n").as_deref(),
            Some("libreoffice-writer")
        );
        assert_eq!(dpkg_owner("dpkg-query: no path found\n"), None);
        assert!(!is_package_name("--force"));
    }
}
