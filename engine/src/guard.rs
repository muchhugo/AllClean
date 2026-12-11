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

/// Folders where installed apps live (macOS). Apps inside can be moved, the folder itself never.
const APP_FOLDERS: &[&str] = &["/Applications"];

pub struct Guard {
    exclusions: Exclusions,
    home: Option<PathBuf>,
    temp: Option<PathBuf>,
}

impl Guard {
    /// A home or temporary folder that is empty, relative or the disk's root is not used,
    /// so a bad value can never open up the whole disk.
    pub fn new(exclusions: Exclusions, home: &Path, temp: &Path) -> Guard {
        let usable =
            |p: &Path| (p.is_absolute() && p.parent().is_some()).then(|| canonical_or_same(p));
        Guard {
            exclusions,
            home: usable(home),
            temp: usable(temp),
        }
    }

    /// True when `path` may be moved to the Trash.
    pub fn allows(&self, path: &Path) -> bool {
        if !path.is_absolute() || has_parent_steps(path) {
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
            if self.exclusions.is_excluded(&full) || !self.inside_allowed_place(&full) {
                return false;
            }
        }
        self.inside_allowed_place(&real)
    }

    fn inside_allowed_place(&self, path: &Path) -> bool {
        if self
            .temp
            .as_deref()
            .is_some_and(|t| strictly_inside(path, t))
        {
            return true;
        }
        if APP_FOLDERS
            .iter()
            .any(|root| strictly_inside(path, Path::new(root)))
        {
            return fsutil::extension(path) == "app";
        }
        let Some(rest) = self.home.as_deref().and_then(|h| path.strip_prefix(h).ok()) else {
            return false;
        };
        if ALWAYS_KEPT
            .iter()
            .any(|kept| starts_with_ignoring_case(rest, Path::new(kept)))
        {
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
        ] {
            assert!(!g.allows(&home.join(kept)), "{kept}");
        }
        assert!(g.allows(&home.join("AppData/Local/Mozilla/Firefox/Profiles/a/cache2")));
        assert!(g.allows(&home.join(".var/app/org.gimp.GIMP/cache")));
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
}
