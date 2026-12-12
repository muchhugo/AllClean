//! Where a read-only listing (big files, the disk map, duplicates) starts: the home
//! folder, or the root of another mounted disk. A requested root that is neither is
//! refused, so a listing can never be pointed at an arbitrary folder through JSON.

use std::path::{Path, PathBuf};

use crate::fsutil;
use crate::guard::Guard;
use crate::model::Rule;
use crate::options::Exclusions;
use crate::volumes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootKind {
    Home,
    /// The root of a mounted disk that is not the system disk.
    Volume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanRoot {
    pub path: PathBuf,
    pub kind: RootKind,
}

impl ScanRoot {
    pub fn is_volume(&self) -> bool {
        self.kind == RootKind::Volume
    }

    /// The guard that judges paths found under this root, with this disk opened up
    /// when the root is a disk.
    pub fn guard(&self, rules: &[Rule], home: &Path, temp_dir: Option<&str>) -> Guard {
        let temp = temp_dir
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let guard = Guard::new(Exclusions::new(rules, home), home, &temp);
        if self.is_volume() {
            guard.with_volumes(vec![self.path.clone()])
        } else {
            guard
        }
    }
}

/// The home folder when nothing (or only blanks) is asked for. Otherwise the asked path
/// must be the home folder or the root of a mounted non-system disk; anything else is `None`.
pub fn resolve(requested: Option<&str>, home: &Path) -> Option<ScanRoot> {
    resolve_with(requested, home, volumes::external_roots)
}

/// Same as [`resolve`], with the list of disk roots (real paths) given, for tests.
pub(crate) fn resolve_with(
    requested: Option<&str>,
    home: &Path,
    known_volumes: impl FnOnce() -> Vec<PathBuf>,
) -> Option<ScanRoot> {
    let home_root = ScanRoot {
        path: home.to_path_buf(),
        kind: RootKind::Home,
    };
    let Some(raw) = requested.filter(|r| !r.trim().is_empty()) else {
        return Some(home_root);
    };
    let real = fsutil::real_path(&volumes::clean_absolute(raw)?);
    if real == fsutil::real_path(home) {
        return Some(home_root);
    }
    known_volumes().contains(&real).then_some(ScanRoot {
        path: real,
        kind: RootKind::Volume,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_home_or_a_known_disk() {
        let base = fsutil::real_path(&std::env::temp_dir())
            .join(format!("allclean-root-{}", std::process::id()));
        let home = base.join("home");
        let disk = base.join("disk");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&disk).unwrap();
        let known = || vec![disk.clone()];
        let text = |p: &Path| p.to_string_lossy().into_owned();

        let default = resolve_with(None, &home, known).unwrap();
        assert_eq!(default.kind, RootKind::Home);
        assert_eq!(default.path, home);
        assert_eq!(
            resolve_with(Some("  "), &home, known).unwrap().kind,
            RootKind::Home
        );
        assert_eq!(
            resolve_with(Some(&text(&home)), &home, known).unwrap().kind,
            RootKind::Home
        );
        let volume = resolve_with(Some(&text(&disk)), &home, known).unwrap();
        assert!(volume.is_volume());

        for bad in [
            text(&base),
            text(&disk.join("inside")),
            text(&disk.join("../home")),
            "relative".to_string(),
        ] {
            assert!(resolve_with(Some(&bad), &home, known).is_none(), "{bad}");
        }
        std::fs::remove_dir_all(&base).ok();
    }
}
