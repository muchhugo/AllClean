use std::collections::HashSet;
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
        let mut apps = InstalledApps::default();
        platform::collect(&mut apps, home);

        apps.running_ids = running
            .bundle_ids
            .iter()
            .map(|s| s.to_lowercase())
            .collect();
        apps.running_names = running.names.iter().map(|s| normalize(s)).collect();
        apps.bundle_ids.extend(apps.running_ids.iter().cloned());
        apps.names.extend(apps.running_names.iter().cloned());
        apps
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

    pub fn has_bundle_id(&self, id: &str) -> bool {
        matches_id(&id.to_lowercase(), &self.bundle_ids)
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
                    apps.names.insert(normalize(&stem.to_string_lossy()));
                }
                if let Some(info) = read_info_plist(&p)
                    && let Some(dict) = info.as_dictionary()
                {
                    if let Some(id) = dict.get("CFBundleIdentifier").and_then(|v| v.as_string()) {
                        apps.bundle_ids.insert(id.to_lowercase());
                    }
                    if let Some(n) = dict.get("CFBundleName").and_then(|v| v.as_string()) {
                        apps.names.insert(normalize(n));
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
        for root in [
            Path::new("/Applications"),
            Path::new("/System/Applications"),
            &home.join("Applications"),
        ] {
            visit(apps, root, 2);
        }
        // An app opened from Finder gets a short PATH, so look in the usual places directly.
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
                    // Vendor folders, like "Google\Chrome".
                    for inner in fsutil::children(&p) {
                        if fsutil::is_real_dir(&inner) {
                            apps.names.insert(normalize(&fsutil::file_name(&inner)));
                        }
                    }
                }
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                apps.add_binaries_in(&dir);
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::*;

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
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                apps.add_binaries_in(&dir);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
