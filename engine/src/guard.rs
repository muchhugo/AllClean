//! The last check before anything is moved to the Trash.
//!
//! The interface only sends paths the scan found, but the engine does not take
//! that on trust: a path must sit inside one of the places AllClean cleans, must
//! not be one of the user's main folders, and must not be on the "never delete" list.

use std::path::{Component, Path, PathBuf};

use crate::fsutil;
use crate::options::Exclusions;

/// Folders directly in the home folder that are never moved as a whole.
const KEPT_HOME_FOLDERS: &[&str] = &[
    "Applications",
    "Desktop",
    "Documents",
    "Downloads",
    "Library",
    "Movies",
    "Music",
    "Pictures",
    "Public",
    "Videos",
    "OneDrive",
    "AppData",
    ".ssh",
    ".gnupg",
    ".config",
    ".local",
];

/// Places in the home folder that hold keys, passwords, mail, messages or synced files.
/// Nothing inside them is ever moved, even if the user removed them from the "never delete" list.
const ALWAYS_KEPT: &[&str] = &[
    ".ssh",
    ".gnupg",
    "Library/Keychains",
    "Library/Mail",
    "Library/Messages",
    "Library/Mobile Documents",
    "Library/CloudStorage",
    // Browser and mail profiles: every Firefox edition shares one profiles folder.
    "Library/Application Support/Firefox",
    "Library/Thunderbird",
    // Windows: saved passwords, encryption keys, certificates, synced files, mail and browser profiles.
    "AppData/Roaming/Microsoft/Credentials",
    "AppData/Local/Microsoft/Credentials",
    "AppData/Roaming/Microsoft/Protect",
    "AppData/Roaming/Microsoft/Crypto",
    "AppData/Roaming/Microsoft/SystemCertificates",
    "AppData/Roaming/Thunderbird",
    "AppData/Roaming/Mozilla",
    "OneDrive",
    // Linux: keyrings, password store, mail and browser profiles.
    ".local/share/keyrings",
    ".password-store",
    ".thunderbird",
    ".mozilla",
];

/// Files that hold saved passwords, their keys, bookmarks or autofill in a browser profile.
/// None of them is ever moved, wherever it is and whatever list asks for it, even the
/// privacy cleanup: losing one loses the person's logins or bookmarks for good.
const ALWAYS_KEPT_FILES: &[&str] = &[
    // Chromium browsers (Chrome, Edge, Brave, Vivaldi, Arc, Opera).
    "Login Data",
    "Login Data-journal",
    "Login Data For Account",
    "Login Data For Account-journal",
    "Bookmarks",
    "Bookmarks.bak",
    "Web Data",
    "Web Data-journal",
    // Firefox. Its history lives in places.sqlite together with the bookmarks.
    "logins.json",
    "logins-backup.json",
    "key3.db",
    "key4.db",
    "places.sqlite",
    "places.sqlite-wal",
    "places.sqlite-shm",
    "formhistory.sqlite",
    // Safari.
    "Bookmarks.plist",
];

/// The kept places above that the privacy cleanup may reach into, for the exact files it
/// offers there (a Firefox profile's cookies), and nothing else.
const PRIVACY_REACHES: &[&str] = &[
    "Library/Application Support/Firefox",
    "AppData/Roaming/Mozilla",
    ".mozilla",
];

/// Folders where installed apps live (macOS). Apps inside can be moved, the folder itself never.
const APP_FOLDERS: &[&str] = &["/Applications"];

/// Folders at the top of a disk that belong to the system or to the disk itself.
/// Nothing in them is moved, whatever disk they are on.
const VOLUME_SYSTEM_FOLDERS: &[&str] = &[
    ".Trashes",
    ".Spotlight-V100",
    ".fseventsd",
    ".DocumentRevisions-V100",
    "System Volume Information",
    "$RECYCLE.BIN",
    "lost+found",
    "Windows",
    "ProgramData",
    "Users",
    "Recovery",
];

/// Same as [`VOLUME_SYSTEM_FOLDERS`], for names that start this way ("Program Files (x86)").
const VOLUME_SYSTEM_PREFIXES: &[&str] = &["Program Files"];

pub struct Guard {
    exclusions: Exclusions,
    home: Option<PathBuf>,
    temp: Option<PathBuf>,
    volumes: Vec<PathBuf>,
    places: Vec<(PathBuf, bool)>,
}

impl Guard {
    /// A home or temporary folder that is empty, relative or the disk's root is not used,
    /// so a bad value can never open up the whole disk. Nor is a temporary folder that is
    /// the home folder or holds it (a TMPDIR set to `~`), so the home folder's own rules
    /// can never be skipped that way.
    pub fn new(exclusions: Exclusions, home: &Path, temp: &Path) -> Guard {
        let usable =
            |p: &Path| (p.is_absolute() && p.parent().is_some()).then(|| canonical_or_same(p));
        let home = usable(home);
        let temp = usable(temp).filter(|t| home.as_deref().is_none_or(|h| !h.starts_with(t)));
        Guard {
            exclusions,
            home,
            temp,
            volumes: Vec::new(),
            places: Vec::new(),
        }
    }

    /// Also allows the catalog's places outside the home folder, like `C:\Windows\Temp` or
    /// `/var/tmp` ([`crate::catalog::places_outside_home`]). `true` allows only what is
    /// inside the place, never the place itself. Places at the top of the file tree, or
    /// that hold the home folder, are dropped.
    pub fn with_places(mut self, places: Vec<(PathBuf, bool)>) -> Guard {
        let home = self.home.clone();
        self.places = places
            .into_iter()
            .filter(|(p, _)| p.is_absolute() && p.parent().and_then(Path::parent).is_some())
            .map(|(p, inside_only)| (canonical_or_same(&p), inside_only))
            .filter(|(p, _)| home.as_deref().is_none_or(|h| !h.starts_with(p)))
            .collect();
        self
    }

    /// Also allows paths strictly inside these disks. Pass only roots the engine checked
    /// against its own listing ([`crate::volumes::validated`]). A root that holds the home
    /// folder is dropped, so the home folder's own rules can never be skipped this way.
    pub fn with_volumes(mut self, roots: Vec<PathBuf>) -> Guard {
        let home = self.home.clone();
        self.volumes = roots
            .into_iter()
            .filter(|root| is_usable_volume_root(root))
            .map(|root| canonical_or_same(&root))
            .filter(|root| home.as_deref().is_none_or(|h| !h.starts_with(root)))
            .collect();
        self
    }

    /// True when `path` is on the "never delete" list, or inside something that is.
    pub fn is_protected(&self, path: &Path) -> bool {
        self.exclusions.is_excluded(path) || self.exclusions.is_excluded(&fsutil::real_path(path))
    }

    /// True when `path` is a folder with something inside that a "never delete" pattern
    /// matches, like `art/cover.psd` inside `art` with the rule `*.psd`. Such a folder
    /// can't go as a whole. Walks the whole folder, so call it after [`Guard::allows`].
    pub fn holds_protected(&self, path: &Path) -> bool {
        self.exclusions.holds_pattern_match(path)
    }

    /// True when `path` may be moved to the Trash.
    pub fn allows(&self, path: &Path) -> bool {
        if !path.is_absolute() || has_parent_steps(path) || is_kept_file(path) {
            return false;
        }
        if self.exclusions.is_excluded(path) {
            return false;
        }
        // Judge the real location too, so a link in the middle of the path cannot point elsewhere.
        let real = resolve_parent(path);
        if self.exclusions.is_excluded(&real) {
            return false;
        }
        // The item itself, unless it is a link (the Trash moves the link, not its target):
        // catches a short name like DOCUME~1 for a protected folder.
        let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
        if !is_link {
            let full = fsutil::real_path(path);
            if self.exclusions.is_excluded(&full)
                || is_kept_file(&full)
                || !self.inside_allowed_place(&full)
            {
                return false;
            }
        }
        self.inside_allowed_place(&real)
    }

    /// True when `path` is a file the privacy cleanup may remove: one of the names it offers
    /// ([`crate::privacy::is_offered_name`]), really inside the home folder, off the "never
    /// delete" list, and outside the kept places except a browser profile's. Only items of
    /// that category are checked this way; everything else goes through [`Guard::allows`].
    pub fn allows_privacy_file(&self, path: &Path) -> bool {
        if !path.is_absolute() || has_parent_steps(path) || is_kept_file(path) {
            return false;
        }
        let Some(home) = self.home.as_deref() else {
            return false;
        };
        if !path
            .file_name()
            .is_some_and(|name| crate::privacy::is_offered_name(&name.to_string_lossy()))
        {
            return false;
        }
        let real = resolve_parent(path);
        if self.is_protected(path) || self.exclusions.is_excluded(&real) || is_kept_file(&real) {
            return false;
        }
        let Ok(rest) = real.strip_prefix(home) else {
            return false;
        };
        if rest.components().count() < 2 {
            return false;
        }
        !is_always_kept(home, &real)
            || PRIVACY_REACHES
                .iter()
                .any(|reach| starts_with_ignoring_case(rest, Path::new(reach)))
    }

    fn inside_allowed_place(&self, path: &Path) -> bool {
        if self
            .temp
            .as_deref()
            .is_some_and(|t| strictly_inside(path, t))
        {
            return true;
        }
        if self.places.iter().any(|(place, inside_only)| {
            strictly_inside(path, place) || (!inside_only && path == place)
        }) {
            return true;
        }
        if APP_FOLDERS
            .iter()
            .any(|root| strictly_inside(path, Path::new(root)))
        {
            return fsutil::extension(path) == "app";
        }
        let Some(home) = self.home.as_deref() else {
            return self.inside_volume(path);
        };
        let Ok(rest) = path.strip_prefix(home) else {
            return self.inside_volume(path);
        };
        if is_always_kept(home, path) {
            return false;
        }
        let mut parts = rest.components();
        let Some(first) = parts.next() else {
            return false;
        };
        let is_direct_child = parts.next().is_none();
        let first = first.as_os_str().to_string_lossy();
        !(is_direct_child
            && KEPT_HOME_FOLDERS
                .iter()
                .any(|k| k.eq_ignore_ascii_case(&first)))
    }
}

/// True when `path` is one of the places in the home folder that hold keys, passwords,
/// mail or browser profiles, or is inside one, or is a file with saved passwords or
/// bookmarks anywhere. Nothing there is ever moved.
pub(crate) fn is_always_kept(home: &Path, path: &Path) -> bool {
    is_kept_file(path)
        || path.strip_prefix(home).is_ok_and(|rest| {
            ALWAYS_KEPT
                .iter()
                .any(|kept| starts_with_ignoring_case(rest, Path::new(kept)))
        })
}

/// True when the last part of `path` names a file with saved passwords, their keys,
/// bookmarks or autofill ([`ALWAYS_KEPT_FILES`]). Compared without case, as Windows and
/// the Mac's usual disks do.
pub(crate) fn is_kept_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy();
        ALWAYS_KEPT_FILES
            .iter()
            .any(|kept| kept.eq_ignore_ascii_case(&name))
    })
}

impl Guard {
    /// Strictly inside one of the chosen disks, and not in one of its system folders.
    fn inside_volume(&self, path: &Path) -> bool {
        self.volumes.iter().any(|root| {
            let Ok(rest) = path.strip_prefix(root) else {
                return false;
            };
            rest.components()
                .next()
                .is_some_and(|first| !is_volume_system_folder(&first.as_os_str().to_string_lossy()))
        })
    }
}

/// True for a folder at the top of a disk that belongs to the system or the disk itself.
pub fn is_volume_system_folder(name: &str) -> bool {
    VOLUME_SYSTEM_FOLDERS
        .iter()
        .any(|f| f.eq_ignore_ascii_case(name))
        || VOLUME_SYSTEM_PREFIXES.iter().any(|p| {
            name.get(..p.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(p))
        })
}

/// An absolute path that is not the root of the whole file tree on Unix. On Windows a
/// drive's root (`D:\`) is fine: the system drive never reaches here, since the engine's
/// listing marks it as the system disk.
fn is_usable_volume_root(root: &Path) -> bool {
    root.is_absolute() && (cfg!(windows) || root.parent().is_some())
}

fn starts_with_ignoring_case(path: &Path, prefix: &Path) -> bool {
    let mut parts = path.components();
    prefix.components().all(|want| {
        parts.next().is_some_and(|have| {
            have.as_os_str()
                .to_string_lossy()
                .eq_ignore_ascii_case(&want.as_os_str().to_string_lossy())
        })
    })
}

fn has_parent_steps(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

fn strictly_inside(path: &Path, root: &Path) -> bool {
    path != root && path.starts_with(root)
}

fn canonical_or_same(path: &Path) -> PathBuf {
    fsutil::real_path(path)
}

/// The path with its parent folder resolved, leaving the last part as it is
/// (the Trash moves a link itself, not what it points to).
fn resolve_parent(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => canonical_or_same(parent).join(name),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rule, RuleKind};

    fn guard(home: &Path, temp: &Path, protected: &[&str]) -> Guard {
        let rules: Vec<Rule> = protected
            .iter()
            .map(|v| Rule {
                kind: RuleKind::Path,
                value: (*v).into(),
                note: String::new(),
            })
            .collect();
        Guard::new(Exclusions::new(&rules, home), home, temp)
    }

    #[test]
    fn allows_only_cleanable_places() {
        let base = std::env::temp_dir().join(format!("allclean-guard-{}", std::process::id()));
        let home = base.join("home");
        let temp = base.join("tmp");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::fs::create_dir_all(home.join("Library/Caches")).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let g = guard(&home, &temp, &["~/Library/Keychains"]);

        assert!(g.allows(&home.join("Downloads/setup.dmg")));
        assert!(g.allows(&home.join("Library/Caches/com.example")));
        assert!(g.allows(&temp.join("leftover")));
        #[cfg(unix)]
        assert!(g.allows(Path::new("/Applications/Example.app")));
        assert!(!g.allows(Path::new("/Applications/Utilities")));

        assert!(!g.allows(&home));
        assert!(!g.allows(&home.join("Downloads")));
        assert!(!g.allows(&home.join("Library")));
        assert!(!g.allows(&temp));
        assert!(!g.allows(Path::new("/Applications")));
        assert!(!g.allows(Path::new("/System/Library/Caches")));
        assert!(!g.allows(Path::new("relative/path")));
        assert!(!g.allows(&home.join("Downloads/../Documents")));
        assert!(!g.allows(&home.join("Library/Keychains/login.keychain-db")));
        assert!(!g.allows(&home.join("Library")));

        #[cfg(unix)]
        {
            let link = home.join("Downloads/escape");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink("/usr", &link).unwrap();
            assert!(!g.allows(&link.join("bin")));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn catalog_places_allow_what_is_inside_only() {
        let base =
            std::env::temp_dir().join(format!("allclean-guard-places-{}", std::process::id()));
        let home = base.join("home");
        let swept = base.join("system/Temp");
        let file = base.join("system/MEMORY.DMP");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&swept).unwrap();
        let g = guard(&home, &base.join("tmp"), &[])
            .with_places(vec![(swept.clone(), true), (file.clone(), false)]);
        assert!(g.allows(&swept.join("old.tmp")));
        assert!(!g.allows(&swept));
        assert!(g.allows(&file));
        assert!(!g.allows(&base.join("system/other")));
        assert!(!g.allows(&swept.join("../other")));

        // A place at the top of the disk, or one that holds the home folder, is dropped.
        let g = guard(&home, &base.join("tmp"), &[]).with_places(vec![
            (PathBuf::from("/"), true),
            (PathBuf::from("/var"), true),
            (base.clone(), true),
        ]);
        assert!(!g.allows(Path::new("/var/lib/x")));
        assert!(!g.allows(&home.join("Documents")));
        assert!(!g.allows(&base.join("system/Temp/a")));

        // The person's own rules still hold inside a place.
        let keep = swept.join("keep");
        let keep_text = keep.to_string_lossy().into_owned();
        let g = guard(&home, &base.join("tmp"), &[keep_text.as_str()])
            .with_places(vec![(swept.clone(), true)]);
        assert!(!g.allows(&keep));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn keeps_keys_mail_and_synced_files_without_rules() {
        let home = Path::new("/Users/a");
        let g = guard(home, Path::new("/tmp/allclean-none"), &[]);
        assert!(g.allows(&home.join("Library/Caches/x")));
        assert!(!g.allows(&home.join(".ssh/id_ed25519")));
        assert!(!g.allows(&home.join("Library/keychains/login.keychain-db")));
        assert!(!g.allows(&home.join("Library/Mobile Documents/com~apple~CloudDocs/a")));
        for kept in [
            "AppData/Roaming/Microsoft/Protect/S-1-5/key",
            "AppData/Roaming/Microsoft/Crypto/RSA/key",
            "AppData/Roaming/Mozilla/Firefox/Profiles/a/places.sqlite",
            "AppData/Roaming/Thunderbird/Profiles/a/Mail",
            "OneDrive/notes.txt",
            ".local/share/keyrings/login.keyring",
            ".password-store/mail.gpg",
            ".thunderbird/a/Mail",
            ".mozilla/firefox/a/places.sqlite",
            "Library/Application Support/Firefox/Profiles/a.dev-edition-default/logins.json",
            "Library/Application Support/firefox/profiles.ini",
            "Library/Thunderbird/Profiles/a/Mail",
        ] {
            assert!(!g.allows(&home.join(kept)), "{kept}");
        }
        assert!(g.allows(&home.join("AppData/Local/Mozilla/Firefox/Profiles/a/cache2")));
        assert!(g.allows(&home.join("Library/Caches/Firefox/Profiles/a/cache2")));
        assert!(g.allows(&home.join(".var/app/org.gimp.GIMP/cache")));
    }

    #[test]
    fn password_and_bookmark_files_are_always_kept() {
        let home = Path::new("/Users/a");
        let g = guard(home, Path::new("/tmp/allclean-none"), &[]);
        let chrome = "Library/Application Support/Google/Chrome/Default";
        assert!(g.allows(&home.join(chrome).join("History")));
        for kept in [
            "Login Data",
            "Login Data-journal",
            "Login Data For Account",
            "Bookmarks",
            "bookmarks.bak",
            "Web Data",
        ] {
            let path = home.join(chrome).join(kept);
            assert!(!g.allows(&path), "{kept}");
            assert!(is_always_kept(home, &path), "{kept}");
        }
        for kept in [
            ".config/google-chrome/Default/Login Data",
            "AppData/Local/Microsoft/Edge/User Data/Default/Bookmarks",
            ".var/app/org.mozilla.firefox/.mozilla/firefox/a/logins.json",
            "snap/firefox/common/.mozilla/firefox/a/key4.db",
            "snap/firefox/common/.mozilla/firefox/a/places.sqlite",
            "Library/Safari/Bookmarks.plist",
            "Downloads/backup/Login Data",
        ] {
            assert!(!g.allows(&home.join(kept)), "{kept}");
            assert!(!g.allows_privacy_file(&home.join(kept)), "{kept}");
        }
    }

    #[test]
    fn a_temp_folder_that_is_or_holds_the_home_is_ignored() {
        let base =
            std::env::temp_dir().join(format!("allclean-guard-temp-home-{}", std::process::id()));
        let home = base.join("home");
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join("Desktop")).unwrap();
        for temp in [&home, &base] {
            let g = guard(&home, temp, &[]);
            assert!(!g.allows(&home.join(".ssh/id_ed25519")), "{temp:?}");
            assert!(!g.allows(&home.join("Desktop")), "{temp:?}");
            assert!(!g.allows(&home.join("Documents")), "{temp:?}");
            assert!(g.allows(&home.join("Library/Caches/x")), "{temp:?}");
        }
        // A temporary folder inside the home folder is still fine.
        let g = guard(&home, &home.join("tmp"), &[]);
        assert!(g.allows(&home.join("tmp/leftover")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_bad_home_or_temp_never_opens_the_disk() {
        for bad in ["", "/", "relative"] {
            let g = guard(Path::new(bad), Path::new(bad), &[]);
            assert!(
                !g.allows(Path::new("/System/Library/x")),
                "home and temp = {bad:?}"
            );
            assert!(
                !g.allows(Path::new("/Users/a/Library/Caches/x")),
                "home and temp = {bad:?}"
            );
        }
    }

    /// A link partway along the path, or a home folder reached through a link
    /// (like /home -> /var/home), must still meet the user's own "never delete" rules.
    #[cfg(unix)]
    #[test]
    fn user_rules_hold_through_links() {
        use std::os::unix::fs::symlink;
        let base =
            std::env::temp_dir().join(format!("allclean-guard-links-{}", std::process::id()));
        let real_home = base.join("real-home");
        let home = base.join("home");
        let temp = base.join("tmp");
        std::fs::create_dir_all(real_home.join("Projects/keep")).unwrap();
        std::fs::create_dir_all(real_home.join("Downloads")).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(real_home.join("Projects/keep/report.txt"), b"x").unwrap();
        symlink(&real_home, &home).unwrap();
        symlink(real_home.join("Projects/keep"), temp.join("j")).unwrap();
        symlink(real_home.join("Projects/keep"), home.join("Downloads/j")).unwrap();
        let g = guard(&home, &temp, &["~/Projects/keep"]);

        assert!(!g.allows(&home.join("Projects/keep/report.txt")));
        assert!(!g.allows(&real_home.join("Projects/keep/report.txt")));
        assert!(!g.allows(&temp.join("j/report.txt")));
        assert!(!g.allows(&home.join("Downloads/j/report.txt")));
        // The link itself is fine to move; it isn't the protected folder.
        assert!(g.allows(&temp.join("j")));
        assert!(g.allows(&home.join("Downloads/setup.dmg")));

        std::fs::remove_dir_all(&base).ok();
    }

    /// A fake external disk in the temporary folder, with the guard's own home and temp
    /// elsewhere, so only the volume rule can allow anything there.
    struct VolumeSandbox {
        base: PathBuf,
        home: PathBuf,
        temp: PathBuf,
        disk: PathBuf,
    }

    impl VolumeSandbox {
        fn new(name: &str) -> VolumeSandbox {
            let base = fsutil::real_path(&std::env::temp_dir())
                .join(format!("allclean-guard-vol-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&base);
            let sandbox = VolumeSandbox {
                home: base.join("home"),
                temp: base.join("tmp"),
                disk: base.join("disk"),
                base,
            };
            for dir in [&sandbox.home, &sandbox.temp, &sandbox.disk] {
                std::fs::create_dir_all(dir).unwrap();
            }
            sandbox
        }

        fn guard(&self, protected: &[&str]) -> Guard {
            guard(&self.home, &self.temp, protected).with_volumes(vec![self.disk.clone()])
        }
    }

    impl Drop for VolumeSandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn allows_inside_a_chosen_volume_but_never_its_root() {
        let s = VolumeSandbox::new("inside");
        std::fs::create_dir_all(s.disk.join("Projects/old")).unwrap();
        let g = s.guard(&[]);
        assert!(g.allows(&s.disk.join("movie.mkv")));
        assert!(g.allows(&s.disk.join("Projects")));
        assert!(g.allows(&s.disk.join("Projects/old/build")));
        assert!(!g.allows(&s.disk));

        // Without the volume, the default rules are unchanged.
        let plain = guard(&s.home, &s.temp, &[]);
        assert!(!plain.allows(&s.disk.join("movie.mkv")));
    }

    #[test]
    fn keeps_the_system_folders_of_a_volume() {
        let s = VolumeSandbox::new("system");
        let g = s.guard(&[]);
        for kept in [
            ".Trashes",
            ".Trashes/501/file",
            ".Spotlight-V100/Store-V2",
            ".fseventsd/0001",
            ".DocumentRevisions-V100/x",
            "System Volume Information/tracking.log",
            "$RECYCLE.BIN/S-1-5-21/x",
            "$Recycle.Bin",
            "lost+found/#123",
            "Windows/System32",
            "WINDOWS",
            "Program Files/App",
            "Program Files (x86)/App",
            "program files",
            "ProgramData/x",
            "Users/a/Documents",
            "Recovery/x",
        ] {
            assert!(!g.allows(&s.disk.join(kept)), "{kept}");
        }
        // The same names deeper down are ordinary folders.
        assert!(g.allows(&s.disk.join("Backups/Windows")));
        assert!(g.allows(&s.disk.join("Backups/Users/a")));
    }

    #[test]
    fn volume_paths_cannot_step_or_link_out() {
        let s = VolumeSandbox::new("escape");
        let outside = s.base.join("outside");
        std::fs::create_dir_all(outside.join("keep")).unwrap();
        let g = s.guard(&[]);
        assert!(!g.allows(&s.disk.join("..").join("outside/keep")));
        assert!(!g.allows(&s.disk.join("a/../../outside")));
        assert!(!g.allows(&s.disk.join("..")));
        assert!(!g.allows(&s.base.join("disk-other/file")));
        assert!(!g.allows(Path::new("relative/disk/file")));

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = s.disk.join("escape");
            symlink(&outside, &link).unwrap();
            // Through the link, the real place is outside the volume.
            assert!(!g.allows(&link.join("keep")));
            // The link itself sits on the volume, and moving it leaves the target alone.
            assert!(g.allows(&link));

            // A chosen root that is itself a link counts as where it really points.
            let alias = s.base.join("alias");
            symlink(&s.disk, &alias).unwrap();
            let via_alias = guard(&s.home, &s.temp, &[]).with_volumes(vec![alias.clone()]);
            assert!(via_alias.allows(&s.disk.join("file")));
            assert!(!via_alias.allows(&s.disk));
            assert!(!via_alias.allows(&alias));
        }
    }

    #[test]
    fn never_delete_rules_still_hold_on_a_volume() {
        let s = VolumeSandbox::new("rules");
        let keep = s.disk.join("Photos");
        std::fs::create_dir_all(&keep).unwrap();
        let keep_text = keep.to_string_lossy().into_owned();
        let g = s.guard(&[keep_text.as_str()]);
        assert!(!g.allows(&keep));
        assert!(!g.allows(&keep.join("2019/a.jpg")));
        assert!(g.allows(&s.disk.join("Videos/a.mkv")));

        let rules = vec![Rule {
            kind: RuleKind::Pattern,
            value: "*.psd".into(),
            note: String::new(),
        }];
        let g = Guard::new(Exclusions::new(&rules, &s.home), &s.home, &s.temp)
            .with_volumes(vec![s.disk.clone()]);
        assert!(!g.allows(&s.disk.join("art/cover.PSD")));
    }

    #[test]
    fn a_volume_holding_the_home_folder_is_ignored() {
        let s = VolumeSandbox::new("home");
        std::fs::create_dir_all(s.home.join(".ssh")).unwrap();
        let g = guard(&s.home, &s.temp, &[]).with_volumes(vec![s.base.clone()]);
        assert!(!g.allows(&s.home.join(".ssh/id_ed25519")));
        assert!(!g.allows(&s.home.join("Documents")));
        assert!(!g.allows(&s.base.join("outside/file")));
        // A home folder that is itself the volume's root: the volume is dropped too.
        let g = guard(&s.home, &s.temp, &[]).with_volumes(vec![s.home.clone()]);
        assert!(!g.allows(&s.home.join("Documents")));
    }

    #[test]
    fn bad_volume_roots_are_dropped() {
        let s = VolumeSandbox::new("bad");
        for bad in ["", "relative", "/"] {
            let g = guard(&s.home, &s.temp, &[]).with_volumes(vec![PathBuf::from(bad)]);
            assert!(!g.allows(Path::new("/etc/passwd")), "{bad:?}");
            assert!(!g.allows(&s.disk.join("file")), "{bad:?}");
        }
    }
}
