//! What a removed program leaves behind on Windows and Linux.
//!
//! The same care as the Mac's uninstaller and the leftovers search: a folder has to be
//! named exactly like the program (or its maker) to be offered, never a generic word or a
//! vendor folder another installed program could use, and never a folder whose name is
//! close to anything still installed. Only what is tied to the program for sure (its
//! install folder, its Flatpak id) starts ticked.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::linux::Roots;
use super::{LeftoverPlace, Program, ProgramKind, ProgramLeftover, ProgramScope};
use crate::apps::{looks_like_bundle_id, normalize};
use crate::fsutil;
use crate::guard;
use crate::model::Rule;
use crate::orphans::{self, KnownApps, MIN_KNOWN};
use crate::uninstaller::matching::{AppIdentity, is_usable_key, name_keys};

/// A leftover before it is measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub path: PathBuf,
    pub place: LeftoverPlace,
    pub sure: bool,
}

/// The folders a Windows search looks in.
pub(crate) struct WindowsPlaces<'a> {
    pub home: &'a Path,
    /// `%ProgramData%`, shared by every user.
    pub program_data: Option<&'a Path>,
}

/// Words that end a company's name rather than name it: "Discord Inc." keeps `Discord`.
const COMPANY_WORDS: &[&str] = &[
    "inc",
    "llc",
    "ltd",
    "limited",
    "gmbh",
    "corp",
    "corporation",
    "co",
    "company",
    "ag",
    "ab",
    "bv",
    "sa",
    "srl",
    "sro",
    "s",
    "r",
    "o",
    "oy",
    "as",
    "plc",
    "pty",
    "kk",
    "software",
    "technologies",
    "technology",
];

/// Words that end a Windows program's name but not its folders' names: its version and
/// its machine, as in "Python 3.12.1 (64-bit)" or "7-Zip 23.01 (x64)".
const MACHINE_WORDS: &[&str] = &[
    "x64", "x86", "amd64", "arm64", "64-bit", "32-bit", "64bit", "32bit",
];

/// The keys a program's folders can be named by, and its maker's.
struct Keys {
    names: HashSet<String>,
    publisher: Option<String>,
}

impl Keys {
    fn of(identity: &AppIdentity, publisher: Option<&str>) -> Keys {
        let names: HashSet<String> = name_keys(identity).into_iter().collect();
        let publisher = publisher
            .map(publisher_key)
            .filter(|key| is_usable_key(key) && !names.contains(key));
        Keys { names, publisher }
    }

    fn names(&self, folder: &str) -> bool {
        self.names.contains(&normalize(folder))
    }

    /// A folder named after the maker, with or without "Inc." and the like.
    fn maker(&self, folder: &str) -> bool {
        self.publisher
            .as_deref()
            .is_some_and(|maker| maker == normalize(folder) || maker == publisher_key(folder))
    }
}

/// A maker's name without "Inc.", "GmbH" and the like.
fn publisher_key(publisher: &str) -> String {
    let mut words: Vec<String> = publisher
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    while words.len() > 1
        && words
            .last()
            .is_some_and(|w| COMPANY_WORDS.contains(&w.as_str()))
    {
        words.pop();
    }
    words.concat()
}

/// A Windows program's name without what follows it in brackets or its version at the end.
pub(crate) fn plain_name(name: &str, version: Option<&str>) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    let mut words: Vec<&str> = out.split_whitespace().collect();
    while let Some(last) = words.last() {
        let lower = last.to_lowercase();
        let is_version = lower.starts_with(|c: char| c.is_ascii_digit())
            || lower
                .strip_prefix('v')
                .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            || version.is_some_and(|v| v.eq_ignore_ascii_case(last));
        if words.len() > 1 && (is_version || MACHINE_WORDS.contains(&lower.as_str())) {
            words.pop();
        } else {
            break;
        }
    }
    words.join(" ")
}

fn last_part(path: &str) -> String {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Lowercase, so `C:\Foo` and `c:\foo` are one folder on Windows.
fn claim(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase().replace('\\', "/"))
}

fn real_dirs(dir: &Path) -> Vec<PathBuf> {
    fsutil::children(dir)
        .into_iter()
        .filter(|p| fsutil::is_real_dir(p))
        .collect()
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Leftovers of a removed Windows program. `listing` is what is installed now.
pub(crate) fn windows(
    program: &Program,
    places: &WindowsPlaces,
    known: &KnownApps,
    listing: &[Program],
) -> Vec<Found> {
    let identity = AppIdentity {
        name: plain_name(&program.name, program.version.as_deref()),
        file_stem: program
            .location
            .as_deref()
            .map(last_part)
            .unwrap_or_default(),
        ..AppIdentity::default()
    };
    let keys = Keys::of(&identity, program.publisher.as_deref());
    let free = |name: &str| {
        !orphans::is_shared_windows(name) && known.len() >= MIN_KNOWN && !known.matches(name)
    };

    let mut found = Vec::new();
    found.extend(install_folder(program, places, &keys, listing));
    let home = places.home;
    let mut data = vec![
        home.join("AppData/Roaming"),
        home.join("AppData/Local"),
        home.join("AppData/LocalLow"),
    ];
    data.extend(places.program_data.map(Path::to_path_buf));
    for base in &data {
        found.extend(named_folders(base, LeftoverPlace::Data, &keys, &free));
    }
    let mut menus = vec![home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs")];
    menus.extend(
        places
            .program_data
            .map(|p| p.join("Microsoft/Windows/Start Menu/Programs")),
    );
    for menu in &menus {
        found.extend(shortcuts(menu, &keys, &free));
    }
    outermost(found)
}

/// The folder the program was installed in, when it is still there, is not a place that
/// holds other programs or the person's files, and no other program is installed in it,
/// around it or inside it.
fn install_folder(
    program: &Program,
    places: &WindowsPlaces,
    keys: &Keys,
    listing: &[Program],
) -> Option<Found> {
    let home = places.home;
    let path = PathBuf::from(program.location.as_deref()?);
    if !path.is_absolute() || !fsutil::is_real_dir(&path) || holds_others(&path, places) {
        return None;
    }
    let folder = fsutil::file_name(&path);
    let sure = keys.names(&folder) || keys.maker(&folder);
    let depth = path
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .count();
    // A folder right at the top of a disk is only taken when it bears the program's name.
    if depth < 2 && !sure {
        return None;
    }
    if depth == 1 && guard::is_volume_system_folder(&folder) {
        return None;
    }
    if home.starts_with(&path) || guard::is_always_kept(home, &path) {
        return None;
    }
    let mine = claim(&path);
    let shared = listing
        .iter()
        .filter(|other| other.id != program.id)
        .filter_map(|other| other.location.as_deref())
        .map(|other| claim(Path::new(other)))
        .any(|other| other.starts_with(&mine) || mine.starts_with(&other));
    (!shared).then_some(Found {
        path,
        place: LeftoverPlace::InstallFolder,
        sure,
    })
}

/// Folders that hold many programs or the person's own files. Some installers write one of
/// these as their install folder, which must never be offered as the program's.
fn holds_others(path: &Path, places: &WindowsPlaces) -> bool {
    let home = places.home;
    let mut containers = vec![
        home.join("AppData"),
        home.join("AppData/Local"),
        home.join("AppData/Local/Programs"),
        home.join("AppData/Roaming"),
        home.join("AppData/LocalLow"),
    ];
    containers.extend(places.program_data.map(Path::to_path_buf));
    let mine = claim(path);
    let name = fsutil::file_name(path);
    home.starts_with(path)
        || path
            .parent()
            .is_some_and(|parent| claim(parent) == claim(home))
        || containers.iter().any(|c| claim(c) == mine)
        || orphans::is_shared_windows(&name)
        || guard::is_volume_system_folder(&name)
}

/// Folders in `base` named like the program, and its maker's folder: whole when everything
/// inside is the program's and nothing else installed shares the maker, otherwise only the
/// program's own folder inside it.
fn named_folders(
    base: &Path,
    place: LeftoverPlace,
    keys: &Keys,
    free: &dyn Fn(&str) -> bool,
) -> Vec<Found> {
    let mut found = Vec::new();
    for dir in real_dirs(base) {
        let name = fsutil::file_name(&dir);
        if keys.names(&name) {
            if free(&name) {
                found.push(Found {
                    path: dir,
                    place,
                    sure: false,
                });
            }
            continue;
        }
        if !keys.maker(&name) {
            continue;
        }
        let inside = real_dirs(&dir);
        let own: Vec<PathBuf> = inside
            .iter()
            .filter(|p| {
                let inner = fsutil::file_name(p);
                keys.names(&inner) && free(&inner)
            })
            .cloned()
            .collect();
        let only_its_own = own.len() == inside.len();
        if only_its_own && free(&name) {
            found.push(Found {
                path: dir,
                place,
                sure: false,
            });
        } else {
            found.extend(own.into_iter().map(|path| Found {
                path,
                place,
                sure: false,
            }));
        }
    }
    found
}

/// Shortcuts and shortcut folders in a Start menu named like the program.
fn shortcuts(menu: &Path, keys: &Keys, free: &dyn Fn(&str) -> bool) -> Vec<Found> {
    fsutil::children(menu)
        .into_iter()
        .filter(|path| !is_link(path))
        .filter(|path| {
            let name = fsutil::file_name(path);
            if fsutil::is_real_dir(path) {
                (keys.names(&name) || keys.maker(&name)) && free(&name)
            } else {
                let is_shortcut = fsutil::extension(path).eq_ignore_ascii_case("lnk");
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                is_shortcut && keys.names(&stem) && free(&stem)
            }
        })
        .map(|path| Found {
            path,
            place: LeftoverPlace::Shortcut,
            sure: false,
        })
        .collect()
}

/// Leftovers of a removed Linux program.
pub(crate) fn linux(program: &Program, roots: &Roots, known: &KnownApps) -> Vec<Found> {
    let launcher_stem = program
        .launcher
        .as_deref()
        .map(|l| last_part(l).trim_end_matches(".desktop").to_string());
    let stem = match program.kind {
        ProgramKind::AppImage => program
            .location
            .as_deref()
            .map(last_part)
            .and_then(|f| orphans::appimage_name(&f))
            .or(launcher_stem.clone()),
        ProgramKind::Snap => program.package_id.clone(),
        _ => launcher_stem.clone(),
    }
    .unwrap_or_default();
    // A reverse-domain id is the program's for sure: Flatpak's, or a launcher named that way.
    let ids: HashSet<String> = program
        .package_id
        .iter()
        .chain(launcher_stem.iter())
        .filter(|id| looks_like_bundle_id(id))
        .map(|id| id.to_lowercase())
        .filter(|id| !flatpak_installed(roots, id))
        .collect();
    let identity = AppIdentity {
        name: program.name.clone(),
        file_stem: stem,
        bundle_id: program
            .package_id
            .clone()
            .filter(|id| looks_like_bundle_id(id))
            .unwrap_or_default(),
        ..AppIdentity::default()
    };
    let keys = Keys::of(&identity, None);
    let free = |name: &str| {
        !orphans::is_shared_linux(name) && known.len() >= MIN_KNOWN && !known.matches(name)
    };

    let home = &roots.home;
    let mut found = Vec::new();
    for (dir, place) in [
        (".config", LeftoverPlace::Settings),
        (".local/share", LeftoverPlace::Data),
        (".cache", LeftoverPlace::Cache),
    ] {
        for path in real_dirs(&home.join(dir)) {
            let name = fsutil::file_name(&path);
            if orphans::is_shared_linux(&name) {
                continue;
            }
            if ids.contains(&name.to_lowercase()) {
                found.push(Found {
                    path,
                    place,
                    sure: true,
                });
            } else if keys.names(&name) && free(&name) {
                found.push(Found {
                    path,
                    place,
                    sure: false,
                });
            }
        }
    }
    found.extend(package_data(program, roots));
    outermost(found)
}

fn flatpak_installed(roots: &Roots, id: &str) -> bool {
    [ProgramScope::User, ProgramScope::System]
        .iter()
        .any(|scope| {
            real_dirs(&roots.flatpak_apps(*scope))
                .iter()
                .any(|dir| fsutil::file_name(dir).eq_ignore_ascii_case(id))
        })
}

/// The data folder Flatpak (`~/.var/app/<id>`) or Snap (`~/snap/<name>`) gave the program.
fn package_data(program: &Program, roots: &Roots) -> Option<Found> {
    let id = program.package_id.as_deref()?;
    let path = match program.kind {
        ProgramKind::Flatpak
            if super::linux::is_flatpak_id(id) && !flatpak_installed(roots, id) =>
        {
            roots.home.join(".var/app").join(id)
        }
        ProgramKind::Snap if super::linux::is_snap_name(id) => roots.home.join("snap").join(id),
        _ => return None,
    };
    fsutil::is_real_dir(&path).then_some(Found {
        path,
        place: LeftoverPlace::Data,
        sure: true,
    })
}

/// Each path once, and nothing inside another one already offered.
fn outermost(found: Vec<Found>) -> Vec<Found> {
    let claims: Vec<PathBuf> = found.iter().map(|f| claim(&f.path)).collect();
    let mut seen = HashSet::new();
    found
        .into_iter()
        .zip(claims.iter())
        .filter(|(_, mine)| {
            !claims
                .iter()
                .any(|other| other != *mine && mine.starts_with(other))
        })
        .filter(|(_, mine)| seen.insert((*mine).clone()))
        .map(|(f, _)| f)
        .collect()
}

/// Sizes, and whether the guard lets each one go. Places on the "never delete" list are
/// left out.
pub(crate) fn measured(found: Vec<Found>, rules: &[Rule], home: &Path) -> Vec<ProgramLeftover> {
    let mut list: Vec<ProgramLeftover> = found
        .into_iter()
        .filter_map(|f| {
            let verdict = crate::trash_ops::guard_verdict(rules, home, &f.path)?;
            Some(ProgramLeftover {
                size: fsutil::measure(&f.path).0,
                path: f.path.to_string_lossy().into_owned(),
                place: f.place,
                sure: f.sure && verdict,
                removable: verdict,
            })
        })
        .collect();
    list.sort_by(|a, b| {
        b.sure
            .cmp(&a.sure)
            .then(b.removable.cmp(&a.removable))
            .then(b.size.cmp(&a.size))
    });
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::programs::linux::tests::{cleanup, sandbox, write};
    use crate::programs::{ProgramScope, Removal};
    use std::fs;

    fn known(names: &[&str]) -> KnownApps {
        let mut k = KnownApps::default();
        // Enough installed programs that the list counts as read.
        for i in 0..MIN_KNOWN {
            k.add(&format!("filler program {i}"));
        }
        for n in names {
            k.add(n);
        }
        k
    }

    fn program(kind: ProgramKind, name: &str) -> Program {
        Program {
            id: format!("test:{name}"),
            name: name.into(),
            publisher: None,
            version: None,
            size: 0,
            icon: None,
            kind,
            scope: ProgramScope::User,
            location: None,
            launcher: None,
            package_id: None,
            removal: Removal::Uninstaller,
        }
    }

    fn relative(found: &[Found], base: &Path) -> Vec<(String, bool)> {
        let mut list: Vec<(String, bool)> = found
            .iter()
            .map(|f| {
                (
                    f.path
                        .strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    f.sure,
                )
            })
            .collect();
        list.sort();
        list
    }

    #[test]
    fn names_lose_versions_machines_and_company_words() {
        assert_eq!(plain_name("7-Zip 23.01 (x64)", Some("23.01")), "7-Zip");
        assert_eq!(plain_name("Python 3.12.1 (64-bit)", None), "Python");
        assert_eq!(
            plain_name("Mozilla Firefox (x64 en-US)", None),
            "Mozilla Firefox"
        );
        assert_eq!(plain_name("Notepad++ v8.6 x64", None), "Notepad++");
        assert_eq!(plain_name("2048", None), "2048");
        assert_eq!(publisher_key("Discord Inc."), "discord");
        assert_eq!(publisher_key("JetBrains s.r.o."), "jetbrains");
        assert_eq!(publisher_key("Igor Pavlov"), "igorpavlov");
    }

    #[test]
    fn windows_leftovers_are_found_by_exact_names_only() {
        let roots = sandbox("win");
        let home = roots.home.clone();
        let program_data = roots.root.join("ProgramData");
        let install = home.join("AppData/Local/Programs/Obsidian");
        write(&install.join("Obsidian.exe"), "exe");
        write(&home.join("AppData/Roaming/obsidian/config.json"), "{}");
        write(&home.join("AppData/Roaming/ObsidianNotes/x"), "data");
        write(&home.join("AppData/Local/obsidian-updater/x"), "data");
        write(&home.join("AppData/Local/Dynalist Inc/Obsidian/x"), "data");
        write(&home.join("AppData/Local/Dynalist Inc/Other App/x"), "data");
        write(&home.join("AppData/LocalLow/Microsoft/x"), "data");
        write(&program_data.join("Obsidian/x"), "data");
        write(
            &home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Obsidian.lnk"),
            "lnk",
        );
        write(
            &home.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Obsidian Helper.lnk"),
            "lnk",
        );
        let mut obsidian = program(ProgramKind::Windows, "Obsidian 1.5.3");
        obsidian.version = Some("1.5.3".into());
        obsidian.publisher = Some("Dynalist Inc.".into());
        obsidian.location = Some(install.to_string_lossy().into_owned());
        let found = windows(
            &obsidian,
            &WindowsPlaces {
                home: &home,
                program_data: Some(&program_data),
            },
            &known(&["Visual Studio Code"]),
            &[],
        );
        let base = roots.root.parent().unwrap();
        assert_eq!(
            relative(&found, base),
            vec![
                ("home/a/AppData/Local/Dynalist Inc/Obsidian".into(), false),
                ("home/a/AppData/Local/Programs/Obsidian".into(), true),
                (
                    "home/a/AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Obsidian.lnk"
                        .into(),
                    false
                ),
                ("home/a/AppData/Roaming/obsidian".into(), false),
                ("root/ProgramData/Obsidian".into(), false),
            ]
        );
        cleanup(&roots);
    }

    #[test]
    fn folders_something_installed_could_own_are_never_offered() {
        let roots = sandbox("wincollide");
        let home = roots.home.clone();
        let shared = home.join("AppData/Local/Programs/Suite");
        write(&shared.join("a.exe"), "exe");
        write(&home.join("AppData/Roaming/Slack/x"), "data");
        write(&home.join("AppData/Roaming/Acme/Slack/x"), "data");
        write(&home.join("AppData/Roaming/Code/x"), "data");
        write(&home.join("AppData/Roaming/Discord/x"), "data");
        let mut slack = program(ProgramKind::Windows, "Slack");
        slack.publisher = Some("Acme".into());
        slack.location = Some(shared.to_string_lossy().into_owned());
        let mut other = program(ProgramKind::Windows, "Suite Tool");
        other.location = Some(shared.join("tool").to_string_lossy().into_owned());
        let places = WindowsPlaces {
            home: &home,
            program_data: None,
        };
        // Another Slack edition, a product of the same maker, and a folder inside the
        // install folder of another program: none of it is offered.
        let found = windows(
            &slack,
            &places,
            &known(&["Slack Beta", "Acme Notes"]),
            &[other],
        );
        assert!(found.is_empty(), "{found:?}");
        // With too few programs read, nothing found by name is offered.
        let mut few = KnownApps::default();
        few.add("x");
        let found = windows(&slack, &places, &few, &[]);
        assert!(
            found
                .iter()
                .all(|f| f.place == LeftoverPlace::InstallFolder),
            "{found:?}"
        );
        // Generic and vendor names are never keys.
        let code = program(ProgramKind::Windows, "Code");
        assert!(windows(&code, &places, &known(&[]), &[]).is_empty());
        cleanup(&roots);
    }

    #[test]
    fn an_install_folder_is_sure_only_when_it_bears_the_programs_name() {
        let roots = sandbox("wintop");
        let home = roots.home.clone();
        let places = WindowsPlaces {
            home: &home,
            program_data: None,
        };
        let mut game = program(ProgramKind::Windows, "Space Game");
        // The folder that holds the home folder is never offered.
        game.location = Some(home.parent().unwrap().to_string_lossy().into_owned());
        assert!(windows(&game, &places, &known(&[]), &[]).is_empty());
        // A folder with another name is shown, but left unticked.
        let other = roots.root.join("Games");
        fs::create_dir_all(&other).unwrap();
        game.location = Some(other.to_string_lossy().into_owned());
        let found = windows(&game, &places, &known(&[]), &[]);
        assert_eq!(found.len(), 1);
        assert!(!found[0].sure);
        // Places that hold other programs or the person's files never are, whatever an
        // installer wrote.
        for place in [
            home.join("AppData/Local"),
            home.join("AppData/Local/Programs"),
            home.join("Space Game"),
            roots.root.join("Program Files"),
            roots.root.join("x/Common Files"),
        ] {
            fs::create_dir_all(&place).unwrap();
            game.location = Some(place.to_string_lossy().into_owned());
            let found = windows(&game, &places, &known(&[]), &[]);
            assert!(found.is_empty(), "{place:?}: {found:?}");
        }
        let named = roots.root.join("Space Game");
        fs::create_dir_all(&named).unwrap();
        game.location = Some(named.to_string_lossy().into_owned());
        assert!(windows(&game, &places, &known(&[]), &[])[0].sure);
        cleanup(&roots);
    }

    #[test]
    fn linux_leftovers_by_id_are_sure_and_by_name_are_not() {
        let roots = sandbox("linux");
        let home = roots.home.clone();
        write(&home.join(".var/app/com.spotify.Client/config/x"), "data");
        write(&home.join(".config/com.spotify.Client/x"), "data");
        write(&home.join(".config/spotify/prefs"), "data");
        write(&home.join(".cache/spotify/x"), "data");
        write(&home.join(".config/spotify-tui/x"), "data");
        write(&home.join(".config/pulse/x"), "data");
        write(&home.join(".local/share/applications/x"), "data");
        let mut spotify = program(ProgramKind::Flatpak, "Spotify");
        spotify.package_id = Some("com.spotify.Client".into());
        spotify.launcher = Some(
            home.join(".local/share/flatpak/exports/share/applications/com.spotify.Client.desktop")
                .to_string_lossy()
                .into_owned(),
        );
        let found = linux(&spotify, &roots, &known(&[]));
        assert_eq!(
            relative(&found, &home),
            vec![
                (".cache/spotify".into(), false),
                (".config/com.spotify.Client".into(), true),
                (".config/spotify".into(), false),
                (".var/app/com.spotify.Client".into(), true),
            ]
        );
        // Something installed with a close name keeps the name matches away.
        let found = linux(&spotify, &roots, &known(&["spotify-qt"]));
        assert!(found.iter().all(|f| f.sure), "{found:?}");
        // While the Flatpak is installed for everyone, its id is still taken.
        fs::create_dir_all(roots.root.join("var/lib/flatpak/app/com.spotify.Client")).unwrap();
        let found = linux(&spotify, &roots, &known(&["com.spotify.Client"]));
        assert!(found.is_empty(), "{found:?}");
        cleanup(&roots);
    }

    #[test]
    fn appimage_leftovers_are_named_after_the_file() {
        let roots = sandbox("appimage");
        let home = roots.home.clone();
        write(&home.join(".config/LM-Studio/x"), "data");
        write(&home.join(".config/lmstudio-extra/x"), "data");
        let mut lm = program(ProgramKind::AppImage, "LM Studio");
        lm.location = Some(
            home.join("Applications/LM-Studio-0.3.5-x64.AppImage")
                .to_string_lossy()
                .into_owned(),
        );
        let found = linux(&lm, &roots, &known(&[]));
        assert_eq!(
            relative(&found, &home),
            vec![(".config/LM-Studio".into(), false)]
        );
        cleanup(&roots);
    }

    #[test]
    fn measuring_drops_protected_places_and_marks_what_needs_an_administrator() {
        let roots = sandbox("measure");
        let home = roots.home.clone();
        let mine = home.join(".config/foo");
        let kept = home.join(".config/kept");
        let outside = roots.root.join("opt/foo");
        for dir in [&mine, &kept, &outside] {
            write(&dir.join("x"), "data");
        }
        let rules = vec![Rule {
            kind: crate::model::RuleKind::Path,
            value: kept.to_string_lossy().into_owned(),
            note: String::new(),
        }];
        let found = [&mine, &kept, &outside]
            .iter()
            .map(|p| Found {
                path: p.to_path_buf(),
                place: LeftoverPlace::Data,
                sure: true,
            })
            .collect();
        let list = measured(found, &rules, &home);
        assert_eq!(list.len(), 2, "{list:?}");
        assert!(list[0].removable && list[0].sure && list[0].path.ends_with("foo"));
        assert!(!list[1].removable && !list[1].sure);
        cleanup(&roots);
    }
}
