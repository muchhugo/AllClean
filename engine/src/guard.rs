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

/// Folders where installed apps live (macOS). Apps inside can be moved, the folder itself never.
const APP_FOLDERS: &[&str] = &["/Applications"];

pub struct Guard {
    exclusions: Exclusions,
    home: PathBuf,
    temp: PathBuf,
}

impl Guard {
    pub fn new(exclusions: Exclusions, home: &Path, temp: &Path) -> Guard {
        Guard {
            exclusions,
            home: canonical_or_same(home),
            temp: canonical_or_same(temp),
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
        self.inside_allowed_place(&real)
    }

    fn inside_allowed_place(&self, path: &Path) -> bool {
        if strictly_inside(path, &self.temp) {
            return true;
        }
        if APP_FOLDERS
            .iter()
            .any(|root| strictly_inside(path, Path::new(root)))
        {
            return fsutil::extension(path) == "app";
        }
        let Ok(rest) = path.strip_prefix(&self.home) else {
            return false;
        };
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

fn has_parent_steps(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

fn strictly_inside(path: &Path, root: &Path) -> bool {
    path != root && path.starts_with(root)
}

fn canonical_or_same(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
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
}
