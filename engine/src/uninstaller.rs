//! Lists installed apps with the files they keep in the user's Library, so an app
//! and its leftovers can go to the Trash together. Only matches exact names and
//! bundle ids: a folder that merely looks related is never offered.

use std::sync::atomic::AtomicBool;

use crate::model::{AppsRequest, AppsResult};

pub fn list_apps(request: &AppsRequest, progress: &mut dyn FnMut(&str)) -> AppsResult {
    list_apps_cancellable(request, progress, &AtomicBool::new(false))
}

/// Same as [`list_apps`], but stops soon after `cancel` becomes true: it is checked before
/// each app is measured. A stopped listing returns no apps and `cancelled: true`.
pub fn list_apps_cancellable(
    request: &AppsRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> AppsResult {
    platform::list_apps(request, progress, cancel)
}

#[cfg(target_os = "macos")]
mod platform {
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    use crate::apps::{normalize, read_info_plist};
    use crate::fsutil;
    use crate::model::{AppsRequest, AppsResult, InstalledApp, Leftover, LeftoverKind};
    use crate::options::Exclusions;
    use crate::scanner::APP_CACHE_FOLDERS;

    /// Vendor folders shared by several apps. Never offered on a name match.
    const SHARED_NAMES: &[&str] = &[
        "apple",
        "google",
        "microsoft",
        "adobe",
        "jetbrains",
        "mozilla",
    ];

    struct Bundle {
        path: PathBuf,
        name: String,
        bundle_id: String,
        version: Option<String>,
    }

    pub fn list_apps(
        request: &AppsRequest,
        progress: &mut dyn FnMut(&str),
        cancel: &AtomicBool,
    ) -> AppsResult {
        let home = request
            .home
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(fsutil::home);
        let exclusions = Exclusions::new(&request.rules, &home);
        let roots: Vec<PathBuf> = if request.app_dirs.is_empty() {
            vec![PathBuf::from("/Applications"), home.join("Applications")]
        } else {
            request.app_dirs.iter().map(PathBuf::from).collect()
        };
        let own_id = request.own_bundle_id.to_lowercase();
        let running_ids: HashSet<String> = request
            .running
            .bundle_ids
            .iter()
            .map(|s| s.to_lowercase())
            .collect();

        let mut bundles = Vec::new();
        for root in &roots {
            collect_bundles(root, 1, &mut bundles);
        }

        // Two copies of an app (or a "Foo" and "Foo 2") share one set of data, so data
        // claimed by more than one bundle is never offered with either of them.
        let mut id_count: HashMap<String, usize> = HashMap::new();
        let mut name_count: HashMap<String, usize> = HashMap::new();
        for bundle in &bundles {
            *id_count.entry(bundle.bundle_id.to_lowercase()).or_default() += 1;
            *name_count.entry(normalize(&bundle.name)).or_default() += 1;
        }

        let mut apps = Vec::new();
        for bundle in bundles {
            if cancel.load(Ordering::Relaxed) {
                return AppsResult {
                    cancelled: true,
                    ..AppsResult::default()
                };
            }
            let id = bundle.bundle_id.to_lowercase();
            if id.is_empty() || id.starts_with("com.apple.") || id == own_id {
                continue;
            }
            if exclusions.is_excluded(&bundle.path) {
                continue;
            }
            progress(&bundle.name);
            let (size, _) = fsutil::measure(&bundle.path);
            let shared = Shared {
                id: id_count.get(&id).copied().unwrap_or(0) > 1,
                name: name_count
                    .get(&normalize(&bundle.name))
                    .copied()
                    .unwrap_or(0)
                    > 1,
            };
            let lib = home.join("Library");
            let paths: Vec<PathBuf> = leftover_paths(&home, &bundle, shared)
                .into_iter()
                .filter(|p| !exclusions.is_excluded(p))
                .collect();
            let caches: Vec<Leftover> = cache_paths(&lib, &paths)
                .into_iter()
                .filter(|p| !exclusions.is_excluded(p))
                .map(|p| measured(p, LeftoverKind::Cache))
                .collect();
            let leftovers: Vec<Leftover> = paths
                .into_iter()
                .map(|p| {
                    let kind = kind_of(&lib, &p);
                    measured(p, kind)
                })
                .collect();
            let leftover_size = leftovers.iter().map(|l| l.size).sum();
            let cache_size = caches.iter().map(|l| l.size).sum();
            apps.push(InstalledApp {
                path: bundle.path.to_string_lossy().into_owned(),
                running: running_ids.contains(&id),
                name: bundle.name,
                bundle_id: bundle.bundle_id,
                version: bundle.version,
                size,
                leftovers,
                leftover_size,
                caches,
                cache_size,
            });
        }
        apps.sort_by_key(|a| std::cmp::Reverse(a.size + a.leftover_size));
        AppsResult {
            apps,
            supported: true,
            cancelled: false,
        }
    }

    fn measured(path: PathBuf, kind: LeftoverKind) -> Leftover {
        Leftover {
            size: fsutil::measure(&path).0,
            path: path.to_string_lossy().into_owned(),
            kind,
        }
    }

    /// Sorts a leftover by the Library folder it sits in.
    pub(super) fn kind_of(lib: &Path, path: &Path) -> LeftoverKind {
        let first = path
            .strip_prefix(lib)
            .ok()
            .and_then(|rest| rest.components().next())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_default();
        match first.as_str() {
            "Caches" | "Saved Application State" => LeftoverKind::Cache,
            "Logs" => LeftoverKind::Logs,
            "Preferences" => LeftoverKind::Settings,
            _ => LeftoverKind::Data,
        }
    }

    /// The caches among an app's leftovers, and the ones inside its data folders: the
    /// Chromium cache folders in Application Support and the Caches folder of its container.
    pub(super) fn cache_paths(lib: &Path, leftovers: &[PathBuf]) -> Vec<PathBuf> {
        let mut caches = Vec::new();
        for path in leftovers {
            match kind_of(lib, path) {
                LeftoverKind::Cache => caches.push(path.clone()),
                LeftoverKind::Data if path.starts_with(lib.join("Application Support")) => {
                    caches.extend(
                        APP_CACHE_FOLDERS
                            .iter()
                            .map(|folder| path.join(folder))
                            .filter(|p| fsutil::is_real_dir(p)),
                    );
                }
                LeftoverKind::Data if path.starts_with(lib.join("Containers")) => {
                    let inner = path.join("Data/Library/Caches");
                    if fsutil::is_real_dir(&inner) {
                        caches.push(inner);
                    }
                }
                _ => {}
            }
        }
        caches
    }

    fn collect_bundles(dir: &Path, depth: u32, out: &mut Vec<Bundle>) {
        for p in fsutil::children(dir) {
            if fsutil::file_name(&p).starts_with('.') {
                continue;
            }
            if fsutil::extension(&p) == "app" {
                if let Some(bundle) = read_bundle(&p) {
                    out.push(bundle);
                }
            } else if depth > 0 && fsutil::is_real_dir(&p) {
                collect_bundles(&p, depth - 1, out);
            }
        }
    }

    fn read_bundle(path: &Path) -> Option<Bundle> {
        if !fsutil::is_real_dir(path) {
            return None;
        }
        let info = read_info_plist(path)?;
        let dict = info.as_dictionary()?;
        let text = |key: &str| dict.get(key).and_then(|v| v.as_string()).map(str::to_owned);
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        Some(Bundle {
            path: path.to_path_buf(),
            name: text("CFBundleDisplayName")
                .or_else(|| text("CFBundleName"))
                .unwrap_or(stem),
            bundle_id: text("CFBundleIdentifier").filter(|id| is_safe_bundle_id(id))?,
            version: text("CFBundleShortVersionString"),
        })
    }

    /// A bundle id becomes part of a path, so it may only hold the characters Apple allows.
    pub(super) fn is_safe_bundle_id(id: &str) -> bool {
        !id.is_empty()
            && !id.starts_with('.')
            && !id.contains("..")
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    }

    #[derive(Clone, Copy)]
    struct Shared {
        id: bool,
        name: bool,
    }

    fn leftover_paths(home: &Path, bundle: &Bundle, shared: Shared) -> Vec<PathBuf> {
        let lib = home.join("Library");
        let id = bundle.bundle_id.as_str();
        let mut candidates = Vec::new();
        if !shared.id {
            candidates = by_id(&lib, id);
        }

        let name_key = normalize(&bundle.name);
        if !shared.name && name_key.len() >= 3 && !SHARED_NAMES.contains(&name_key.as_str()) {
            for folder in ["Application Support", "Caches", "Logs"] {
                candidates.extend(
                    fsutil::children(&lib.join(folder))
                        .into_iter()
                        .filter(|p| normalize(&fsutil::file_name(p)) == name_key),
                );
            }
        }

        let mut seen = HashSet::new();
        candidates
            .into_iter()
            .filter(|p| fsutil::exists(p))
            .filter(|p| seen.insert(p.clone()))
            .collect()
    }

    fn by_id(lib: &Path, id: &str) -> Vec<PathBuf> {
        let mut candidates = vec![
            lib.join("Application Support").join(id),
            lib.join("Caches").join(id),
            lib.join("Containers").join(id),
            lib.join("Application Scripts").join(id),
            lib.join("HTTPStorages").join(id),
            lib.join("HTTPStorages").join(format!("{id}.binarycookies")),
            lib.join("WebKit").join(id),
            lib.join("Logs").join(id),
            lib.join("Cookies").join(format!("{id}.binarycookies")),
            lib.join("Preferences").join(format!("{id}.plist")),
            lib.join("Saved Application State")
                .join(format!("{id}.savedState")),
        ];
        let by_host = lib.join("Preferences/ByHost");
        let prefix = format!("{id}.");
        // ByHost files are "<id>.<host id>.plist". A longer id ("<id>.beta") is another app.
        candidates.extend(fsutil::children(&by_host).into_iter().filter(|p| {
            let name = fsutil::file_name(p);
            name.strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(".plist"))
                .is_some_and(|host| !host.is_empty() && !host.contains('.'))
        }));
        candidates
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::sync::atomic::AtomicBool;

    use crate::model::{AppsRequest, AppsResult};

    pub fn list_apps(
        _request: &AppsRequest,
        _progress: &mut dyn FnMut(&str),
        _cancel: &AtomicBool,
    ) -> AppsResult {
        AppsResult::default()
    }
}
