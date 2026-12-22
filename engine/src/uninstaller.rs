//! Lists installed apps with the files they keep in the user's Library and home folder, so
//! an app and its leftovers can go to the Trash together. Files named after the bundle id are
//! the app's for sure. Files named like the app ("Application Support/minecraft" for the
//! Minecraft Launcher) are offered too, marked as found by name so the person looks first.
//! Anything more than one installed app could own is never offered.

use std::sync::atomic::AtomicBool;

use crate::model::{AppsRequest, AppsResult};

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) mod matching;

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
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::matching::{self, AppIdentity, Candidate};
    use crate::apps::{InstalledApps, read_info_plist};
    use crate::fsutil;
    use crate::model::{AppsRequest, AppsResult, InstalledApp, Leftover, LeftoverKind};
    use crate::options::Exclusions;

    struct Bundle {
        path: PathBuf,
        identity: AppIdentity,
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

        // Every bundle takes part, listed or not, so files that two copies of an app or two
        // apps with one name could own are never offered with either of them.
        let identities: Vec<AppIdentity> = bundles.iter().map(|b| b.identity.clone()).collect();
        let tools = InstalledApps::command_line_tools(&home);
        let found = matching::find_leftovers(&home, &identities, &tools);
        let lib = home.join("Library");

        let mut apps = Vec::new();
        for (bundle, candidates) in bundles.into_iter().zip(found) {
            if cancel.load(Ordering::Relaxed) {
                return AppsResult {
                    cancelled: true,
                    ..AppsResult::default()
                };
            }
            let id = bundle.identity.bundle_id.to_lowercase();
            if id.is_empty() || id.starts_with("com.apple.") || id == own_id {
                continue;
            }
            if exclusions.is_excluded(&bundle.path) {
                continue;
            }
            progress(&bundle.identity.name);
            let (size, _) = fsutil::measure(&bundle.path);
            let candidates: Vec<Candidate> = candidates
                .into_iter()
                .filter(|c| !exclusions.is_excluded(&c.path))
                .collect();
            let caches: Vec<Leftover> = matching::cache_paths(&lib, &candidates)
                .into_iter()
                .filter(|c| !exclusions.is_excluded(&c.path))
                .map(|c| measured(c, LeftoverKind::Cache))
                .collect();
            let leftovers: Vec<Leftover> = candidates
                .into_iter()
                .map(|c| {
                    let kind = matching::kind_of(&lib, &c.path);
                    measured(c, kind)
                })
                .collect();
            let leftover_size = leftovers.iter().map(|l| l.size).sum();
            let cache_size = caches.iter().map(|l| l.size).sum();
            apps.push(InstalledApp {
                path: bundle.path.to_string_lossy().into_owned(),
                running: running_ids.contains(&id),
                name: bundle.identity.name,
                bundle_id: bundle.identity.bundle_id,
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

    fn measured(candidate: Candidate, kind: LeftoverKind) -> Leftover {
        Leftover {
            size: fsutil::measure(&candidate.path).0,
            path: candidate.path.to_string_lossy().into_owned(),
            kind,
            matched_by: candidate.matched_by,
        }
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
            identity: AppIdentity {
                name: text("CFBundleDisplayName")
                    .or_else(|| text("CFBundleName"))
                    .unwrap_or_else(|| stem.clone()),
                file_stem: stem,
                bundle_id: text("CFBundleIdentifier").filter(|id| is_safe_bundle_id(id))?,
            },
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
