use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::fsutil;
use crate::model::RunningApps;

/// What is installed and running right now, used to tell leftovers from live data.
#[derive(Default, Debug, Clone)]
pub struct InstalledApps {
    pub bundle_ids: HashSet<String>,
    pub names: HashSet<String>,
    pub running_ids: HashSet<String>,
    pub running_names: HashSet<String>,
    pub binaries: HashSet<String>,
    /// Where each app's icon can be read, by lowercase bundle id and by normalized name.
    pub icons: HashMap<String, String>,
}

pub fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// "com.company.app" style names.
pub fn looks_like_bundle_id(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() < 3 || s.contains(' ') {
        return false;
    }
    parts.iter().all(|p| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    })
}

/// The last part of a bundle id, as a readable name.
pub fn friendly_name(id: &str) -> String {
    let parts: Vec<&str> = id.split('.').collect();
    if parts.len() >= 2 {
        parts[parts.len() - 1].to_string()
    } else {
        id.to_string()
    }
}

fn matches_id(id: &str, set: &HashSet<String>) -> bool {
    if set.contains(id) {
        return true;
    }
    set.iter()
        .any(|known| id.starts_with(&format!("{known}.")) || known.starts_with(&format!("{id}.")))
}

impl InstalledApps {
    pub fn load(running: &RunningApps, home: &Path) -> InstalledApps {
        let mut apps = InstalledApps::running_only(running);
        platform::collect(&mut apps, home);
        apps.bundle_ids.extend(apps.running_ids.iter().cloned());
        apps.names.extend(apps.running_names.iter().cloned());
        apps
    }

    /// Only what is open now, without looking for what is installed: enough for
    /// [`InstalledApps::is_running`], and quick.
    pub fn running_only(running: &RunningApps) -> InstalledApps {
        InstalledApps {
            running_ids: running
                .bundle_ids
                .iter()
                .map(|s| s.to_lowercase())
                .collect(),
            running_names: running.names.iter().map(|s| normalize(s)).collect(),
            ..InstalledApps::default()
        }
    }

    /// `key` is an app name ("Cursor"), a bundle id ("com.todesktop.x") or a command line tool ("bin:ollama").
    pub fn has(&self, key: &str) -> bool {
        if let Some(bin) = key.strip_prefix("bin:") {
            return self.binaries.contains(&bin.to_lowercase());
        }
        if looks_like_bundle_id(key) {
            return self.has_bundle_id(key);
        }
        self.names.contains(&normalize(key))
    }

    /// Only the command line tools ("claude", "ollama"), lowercase, without the slower look
    /// for apps.
    pub fn command_line_tools(home: &Path) -> HashSet<String> {
        let mut apps = InstalledApps::default();
        platform::collect_binaries(&mut apps, home);
        apps.binaries
    }

    pub fn has_bundle_id(&self, id: &str) -> bool {
        matches_id(&id.to_lowercase(), &self.bundle_ids)
    }

    /// The icon of the app named by `key` (a name or a bundle id), if it is installed.
    pub fn icon_for(&self, key: &str) -> Option<String> {
        if key.starts_with("bin:") {
            return None;
        }
        let id = key.to_lowercase();
        if let Some(path) = self.icons.get(&id) {
            return Some(path.clone());
        }
        if looks_like_bundle_id(key) {
            // A helper's id ("com.tinyspeck.slackmacgap.helper") belongs to its app.
            return self
                .icons
                .iter()
                .filter(|(known, _)| looks_like_bundle_id(known))
                .filter(|(known, _)| id.starts_with(&format!("{known}.")))
                .max_by_key(|(known, _)| known.len())
                .map(|(_, path)| path.clone());
        }
        self.icons.get(&normalize(key)).cloned()
    }

    fn add_icon(&mut self, key: &str, path: &Path) {
        let key = if looks_like_bundle_id(key) {
            key.to_lowercase()
        } else {
            normalize(key)
        };
        if key.len() >= 2 {
            self.icons
                .entry(key)
                .or_insert_with(|| path.to_string_lossy().into_owned());
        }
    }

    pub fn is_running(&self, key: &str) -> bool {
        if key.starts_with("bin:") {
            return false;
        }
        if looks_like_bundle_id(key) {
            return matches_id(&key.to_lowercase(), &self.running_ids);
        }
        self.running_names.contains(&normalize(key))
    }

    fn add_binaries_in(&mut self, dir: &Path) {
        for p in fsutil::children(dir) {
            let mut name = fsutil::file_name(&p).to_lowercase();
            if cfg!(windows)
                && let Some(stem) = name.strip_suffix(".exe")
            {
                name = stem.to_string();
            }
            self.binaries.insert(name);
        }
    }
}

#[cfg(target_os = "macos")]
pub use platform::read_info_plist;

/// Where Mac apps can be, with how many folders deep to look for them: the app folders,
/// the Downloads folder, Steam's games and the Applications folder of other disks. An app
/// found in any of them counts as installed, so its data is never called a leftover.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn mac_app_roots(home: &Path, volumes: &[std::path::PathBuf]) -> Vec<(std::path::PathBuf, u32)> {
    let mut roots = vec![
        (Path::new("/Applications").to_path_buf(), 3),
        (Path::new("/System/Applications").to_path_buf(), 2),
        (home.join("Applications"), 3),
        (home.join("Downloads"), 1),
        (
            home.join("Library/Application Support/Steam/steamapps/common"),
            2,
        ),
    ];
    roots.extend(volumes.iter().map(|v| (v.join("Applications"), 2)));
    roots
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    fn visit(apps: &mut InstalledApps, dir: &Path, depth: u32) {
        for p in fsutil::children(dir) {
            let name = fsutil::file_name(&p);
            if name.starts_with('.') {
                continue;
            }
            if fsutil::extension(&p) == "app" {
                if let Some(stem) = p.file_stem() {
                    let stem = stem.to_string_lossy();
                    apps.names.insert(normalize(&stem));
                    apps.add_icon(&stem, &p);
                }
                if let Some(info) = read_info_plist(&p)
                    && let Some(dict) = info.as_dictionary()
                {
                    if let Some(id) = dict.get("CFBundleIdentifier").and_then(|v| v.as_string()) {
                        apps.bundle_ids.insert(id.to_lowercase());
                        apps.add_icon(id, &p);
                    }
                    if let Some(n) = dict.get("CFBundleName").and_then(|v| v.as_string()) {
                        apps.names.insert(normalize(n));
                        apps.add_icon(n, &p);
                    }
                }
            } else if depth > 0 && fsutil::is_real_dir(&p) {
                visit(apps, &p, depth - 1);
            }
        }
    }

    /// A Mac app keeps its Info.plist in Contents. An iPhone or iPad app installed on a Mac
    /// keeps it inside a wrapped bundle instead.
    pub fn read_info_plist(app: &Path) -> Option<plist::Value> {
        let mut candidates = vec![
            app.join("Contents/Info.plist"),
            app.join("WrappedBundle/Info.plist"),
        ];
        candidates.extend(
            fsutil::children(&app.join("Wrapper"))
                .into_iter()
                .filter(|p| fsutil::extension(p) == "app")
                .map(|p| p.join("Info.plist")),
        );
        candidates
            .into_iter()
            .find_map(|p| plist::Value::from_file(p).ok())
    }

    pub fn collect(apps: &mut InstalledApps, home: &Path) {
        // Other disks are read only with Full Disk Access, so macOS never asks for them.
        let volumes = if crate::scanner::has_full_disk_access_in(home) {
            crate::volumes::external_roots()
        } else {
            Vec::new()
        };
        for (root, depth) in super::mac_app_roots(home, &volumes) {
            visit(apps, &root, depth);
        }
        collect_binaries(apps, home);
    }

    /// An app opened from Finder gets a short PATH, so look in the usual places directly.
    pub fn collect_binaries(apps: &mut InstalledApps, home: &Path) {
        for dir in [
            Path::new("/opt/homebrew/bin"),
            Path::new("/usr/local/bin"),
            &home.join(".local/bin"),
            &home.join(".bun/bin"),
            &home.join(".npm-global/bin"),
            &home.join(".volta/bin"),
            &home.join(".cargo/bin"),
            &home.join(".deno/bin"),
            &home.join(".claude/local"),
            &home.join("bin"),
            Path::new("/opt/local/bin"),
        ] {
            apps.add_binaries_in(dir);
        }
        // Node versions installed with nvm each have their own bin folder.
        for version in fsutil::children(&home.join(".nvm/versions/node")) {
            apps.add_binaries_in(&version.join("bin"));
        }
    }
}

#[cfg(windows)]
mod platform {
    use super::*;

    pub fn collect(apps: &mut InstalledApps, home: &Path) {
        let mut roots = Vec::new();
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(v) = std::env::var(var) {
                roots.push(std::path::PathBuf::from(v));
            }
        }
        roots.push(home.join("AppData/Local/Programs"));
        for root in roots {
            for p in fsutil::children(&root) {
                if fsutil::is_real_dir(&p) {
                    apps.names.insert(normalize(&fsutil::file_name(&p)));
                    add_program_icon(apps, &p);
                    // Vendor folders, like "Google\Chrome".
                    for inner in fsutil::children(&p) {
                        if fsutil::is_real_dir(&inner) {
                            apps.names.insert(normalize(&fsutil::file_name(&inner)));
                            add_program_icon(apps, &inner);
                            // Chrome and Edge keep their program one level down, in "Application".
                            add_program_icon_as(apps, &inner.join("Application"), &inner);
                        }
                    }
                }
            }
        }
        // Apps that update themselves (Discord, Slack, Teams) live in AppData\Local.
        // Only their icon is taken from there; whether they are installed is decided above.
        for p in fsutil::children(&home.join("AppData/Local")) {
            if fsutil::is_real_dir(&p) {
                add_program_icon(apps, &p);
            }
        }
        collect_binaries(apps, home);
    }

    pub fn collect_binaries(apps: &mut InstalledApps, _home: &Path) {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                apps.add_binaries_in(&dir);
            }
        }
    }

    fn add_program_icon(apps: &mut InstalledApps, dir: &Path) {
        add_program_icon_as(apps, dir, dir);
    }

    /// Finds the picture for the program in `dir` and files it under the name of `named`.
    fn add_program_icon_as(apps: &mut InstalledApps, dir: &Path, named: &Path) {
        if let Some(icon) = program_icon(dir) {
            apps.add_icon(&fsutil::file_name(named), &icon);
        }
    }

    /// An `app.ico` next to the program, or the program itself: `<folder>.exe`, or else the
    /// biggest `.exe` that is not an installer, updater or crash reporter.
    pub(super) fn program_icon(dir: &Path) -> Option<std::path::PathBuf> {
        let ico = dir.join("app.ico");
        if ico.is_file() {
            return Some(ico);
        }
        let wanted = format!("{}.exe", fsutil::file_name(dir).to_lowercase());
        let exes: Vec<_> = fsutil::children(dir)
            .into_iter()
            .filter(|p| fsutil::extension(p).eq_ignore_ascii_case("exe") && p.is_file())
            .collect();
        if let Some(exact) = exes
            .iter()
            .find(|p| fsutil::file_name(p).to_lowercase() == wanted)
        {
            return Some(exact.clone());
        }
        const NOT_THE_APP: &[&str] = &[
            "unins", "update", "setup", "install", "crash", "helper", "elevat",
        ];
        exes.into_iter()
            .filter(|p| {
                let name = fsutil::file_name(p).to_lowercase();
                !NOT_THE_APP.iter().any(|w| name.contains(w))
            })
            .max_by_key(|p| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::*;

    use std::path::PathBuf;

    pub fn collect(apps: &mut InstalledApps, home: &Path) {
        for dir in [
            Path::new("/usr/share/applications"),
            &home.join(".local/share/applications"),
        ] {
            for p in fsutil::children(dir) {
                if let Some(stem) = p.file_stem() {
                    apps.names.insert(normalize(&stem.to_string_lossy()));
                }
            }
        }
        // Icons come from every place a launcher can be, Flatpak and Snap included.
        let themes = icon_dirs(home);
        for dir in [
            PathBuf::from("/usr/share/applications"),
            home.join(".local/share/applications"),
            PathBuf::from("/var/lib/flatpak/exports/share/applications"),
            home.join(".local/share/flatpak/exports/share/applications"),
            PathBuf::from("/var/lib/snapd/desktop/applications"),
        ] {
            for p in fsutil::children(&dir) {
                if fsutil::extension(&p) == "desktop" {
                    add_launcher_icon(apps, &p, &themes);
                }
            }
        }
        collect_binaries(apps, home);
    }

    pub fn collect_binaries(apps: &mut InstalledApps, _home: &Path) {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                apps.add_binaries_in(&dir);
            }
        }
    }

    /// Reads the name, program and icon of one `.desktop` launcher.
    fn add_launcher_icon(apps: &mut InstalledApps, launcher: &Path, themes: &[PathBuf]) {
        let Ok(text) = std::fs::read_to_string(launcher) else {
            return;
        };
        let mut icon = None;
        let mut keys: Vec<String> = Vec::new();
        if let Some(stem) = launcher.file_stem() {
            keys.push(stem.to_string_lossy().into_owned());
        }
        for line in text
            .lines()
            .skip_while(|l| l.trim() != "[Desktop Entry]")
            .skip(1)
            .take_while(|l| !l.starts_with('['))
        {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "Icon" => icon = Some(value.to_string()),
                "Name" | "StartupWMClass" => keys.push(value.to_string()),
                "Exec" => {
                    if let Some(program) = value.split_whitespace().next() {
                        let base = program.rsplit('/').next().unwrap_or(program);
                        keys.push(base.to_string());
                    }
                }
                _ => {}
            }
        }
        let Some(file) = icon.and_then(|name| find_icon(&name, themes)) else {
            return;
        };
        for key in keys {
            apps.add_icon(&key, &file);
        }
    }

    /// The icon theme folders, user ones first.
    fn icon_dirs(home: &Path) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        for base in [
            home.join(".local/share/icons"),
            home.join(".local/share/flatpak/exports/share/icons"),
            PathBuf::from("/var/lib/flatpak/exports/share/icons"),
            PathBuf::from("/usr/share/icons"),
        ] {
            for size in ["256x256", "128x128", "96x96", "64x64", "48x48", "scalable"] {
                dirs.push(base.join("hicolor").join(size).join("apps"));
            }
        }
        dirs.push(PathBuf::from("/usr/share/pixmaps"));
        dirs
    }

    /// An `Icon=` value is a file path or a name to look up in the icon theme.
    pub(super) fn find_icon(name: &str, themes: &[PathBuf]) -> Option<PathBuf> {
        let looks_like_picture =
            |p: &Path| matches!(fsutil::extension(p).as_str(), "png" | "svg") && p.is_file();
        if name.starts_with('/') {
            let path = PathBuf::from(name);
            return looks_like_picture(&path).then_some(path);
        }
        // A bare name only: anything with a separator or a parent step is not an icon name.
        if name.is_empty() || name.contains('/') || name.contains("..") {
            return None;
        }
        themes
            .iter()
            .flat_map(|dir| ["png", "svg"].map(|ext| dir.join(format!("{name}.{ext}"))))
            .find(|p| looks_like_picture(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_apps_are_looked_for_outside_the_applications_folder_too() {
        let home = Path::new("/Users/a");
        let roots = mac_app_roots(home, &[Path::new("/Volumes/Games").to_path_buf()]);
        for expected in [
            "/Applications",
            "/Users/a/Applications",
            "/Users/a/Downloads",
            "/Users/a/Library/Application Support/Steam/steamapps/common",
            "/Volumes/Games/Applications",
        ] {
            assert!(
                roots.iter().any(|(p, _)| p == Path::new(expected)),
                "{expected}: {roots:?}"
            );
        }
        // Apps in a folder inside a folder of /Applications ("Adobe/Tools/X.app").
        assert!(
            roots
                .iter()
                .any(|(p, depth)| p == Path::new("/Applications") && *depth >= 3)
        );
    }

    #[test]
    fn bundle_ids() {
        assert!(looks_like_bundle_id("com.google.Chrome"));
        assert!(looks_like_bundle_id("com.todesktop.230313mzl4w4u92"));
        assert!(!looks_like_bundle_id("Google Chrome"));
        assert!(!looks_like_bundle_id("com.apple"));
        assert!(!looks_like_bundle_id("com..x"));
        assert_eq!(friendly_name("com.spotify.client"), "client");
    }

    #[test]
    fn lookups() {
        let mut apps = InstalledApps::default();
        apps.bundle_ids.insert("com.google.chrome".into());
        apps.names.insert(normalize("Visual Studio Code"));
        apps.binaries.insert("ollama".into());
        apps.running_ids.insert("com.google.chrome".into());
        assert!(apps.has("com.google.Chrome"));
        assert!(apps.has_bundle_id("com.google.Chrome.helper"));
        assert!(apps.has("Visual Studio Code"));
        assert!(apps.has("bin:ollama"));
        assert!(!apps.has("bin:codex"));
        assert!(!apps.has("Cursor"));
        assert!(apps.is_running("com.google.Chrome"));
        assert!(!apps.is_running("bin:ollama"));
    }

    #[cfg(windows)]
    #[test]
    fn picks_the_program_not_its_uninstaller() {
        let dir = std::env::temp_dir().join(format!("allclean-exe-{}", std::process::id()));
        let app = dir.join("Paint");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("unins000.exe"), vec![0u8; 9000]).unwrap();
        std::fs::write(app.join("paint.exe"), vec![0u8; 10]).unwrap();
        assert_eq!(
            super::platform::program_icon(&app),
            Some(app.join("paint.exe"))
        );
        std::fs::write(app.join("app.ico"), b"ico").unwrap();
        assert_eq!(
            super::platform::program_icon(&app),
            Some(app.join("app.ico"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
