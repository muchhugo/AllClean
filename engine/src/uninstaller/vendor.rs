//! The folder some installers put an app in, like `/Applications/Adobe Photoshop/` holding
//! `Adobe Photoshop.app`. Once the app is gone the folder is left empty, so it goes too, but
//! only when nothing but a `.DS_Store` is left in it.

use std::path::{Path, PathBuf};

use crate::fsutil;

/// Folders of the system or shared by many apps, never removed even when empty.
const KEPT_FOLDERS: &[&str] = &["utilities", "setapp", "chrome apps.localized"];

/// The folder holding `app` directly inside one of `roots`, when it holds nothing else
/// besides a `.DS_Store`. `None` for an app sitting right in an Applications folder.
pub(crate) fn empty_vendor_folder(app: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let folder = app.parent()?;
    if !is_vendor_folder(folder, roots) {
        return None;
    }
    let only_the_app = fsutil::children(folder)
        .iter()
        .all(|p| p == app || is_ds_store(p));
    only_the_app.then(|| folder.to_path_buf())
}

/// A real folder (not a link) directly inside one of `roots`, and not one of [`KEPT_FOLDERS`].
fn is_vendor_folder(folder: &Path, roots: &[PathBuf]) -> bool {
    let name = fsutil::file_name(folder).to_lowercase();
    folder
        .parent()
        .is_some_and(|parent| roots.iter().any(|root| root == parent))
        && fsutil::is_real_dir(folder)
        && !name.starts_with('.')
        && !KEPT_FOLDERS.contains(&name.as_str())
}

fn is_ds_store(path: &Path) -> bool {
    fsutil::file_name(path) == ".DS_Store" && fsutil::is_regular_file(path)
}

/// Removes `folder` once it holds nothing but a `.DS_Store`. Anything else in it, or a
/// folder outside `roots`, leaves it in place.
pub(crate) fn remove_if_empty(folder: &Path, roots: &[PathBuf]) -> bool {
    if !is_vendor_folder(folder, roots) {
        return false;
    }
    let inside = fsutil::children(folder);
    if !inside.iter().all(|p| is_ds_store(p)) {
        return false;
    }
    for store in &inside {
        if std::fs::remove_file(store).is_err() {
            return false;
        }
    }
    // Fails by itself if something appeared meanwhile.
    std::fs::remove_dir(folder).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mac-uninstaller-vendor-{name}-{}",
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

    #[test]
    fn an_app_alone_in_its_folder_offers_the_folder() {
        let base = sandbox("alone");
        let apps = base.join("Applications");
        let app = apps.join("Adobe X/Adobe X.app");
        write(&app.join("Contents/Info.plist"));
        write(&apps.join("Adobe X/.DS_Store"));
        let roots = vec![apps.clone()];
        assert_eq!(
            empty_vendor_folder(&app, &roots),
            Some(apps.join("Adobe X"))
        );

        // Right in Applications, or with anything else beside it: no folder.
        let plain = apps.join("Plain.app");
        write(&plain.join("Contents/Info.plist"));
        assert_eq!(empty_vendor_folder(&plain, &roots), None);
        write(&apps.join("Adobe X/Uninstall Adobe X.app/Contents/Info.plist"));
        assert_eq!(empty_vendor_folder(&app, &roots), None);
        let utilities = apps.join("Utilities/Tool.app");
        write(&utilities.join("Contents/Info.plist"));
        assert_eq!(empty_vendor_folder(&utilities, &roots), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn the_folder_goes_only_when_nothing_but_ds_store_is_left() {
        let base = sandbox("remove");
        let apps = base.join("Applications");
        let roots = vec![apps.clone()];
        let folder = apps.join("Vendor");
        write(&folder.join(".DS_Store"));
        write(&folder.join("Readme.txt"));
        assert!(!remove_if_empty(&folder, &roots));
        assert!(folder.join("Readme.txt").exists());

        fs::remove_file(folder.join("Readme.txt")).unwrap();
        // Outside the Applications folders: stays.
        assert!(!remove_if_empty(&folder, &[base.join("Elsewhere")]));
        assert!(remove_if_empty(&folder, &roots));
        assert!(!folder.exists());
        assert!(apps.exists());
        let _ = fs::remove_dir_all(&base);
    }
}
