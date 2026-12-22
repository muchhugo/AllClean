//! Walks the disk and lists things the person may want to delete.
//! It only reads. Nothing here moves or deletes a file.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crate::apps::{self, InstalledApps};
use crate::catalog;
use crate::fsutil::{self, children, is_real_dir};
use crate::git;
use crate::guard::{self, Guard};
use crate::l10n::Lang;
use crate::linux_tools;
use crate::model::{Category, Item, PrivacyKind, ScanRequest, ScanResult, TagKind};
use crate::options::Exclusions;
use crate::orphans;
use crate::privacy;
use crate::sweep::{self, Sweep};

const MIN_SIZE: u64 = 1_000_000;

/// Cache folders that Chromium and Electron apps keep inside their Application Support folder.
/// Each one is rebuilt by the app; settings, logins and documents live elsewhere in that folder.
pub(crate) const APP_CACHE_FOLDERS: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GrShaderCache",
    "ShaderCache",
    "Service Worker/CacheStorage",
    "Service Worker/ScriptCache",
    "Crashpad/completed",
];

/// Chromium browsers: where their profiles live (from the home folder), the name to show,
/// and the names to check whether it is open.
fn chromium_browsers() -> &'static [(&'static str, &'static str, &'static [&'static str])] {
    if cfg!(target_os = "macos") {
        &[
            (
                "Library/Application Support/Google/Chrome",
                "Google Chrome",
                &["com.google.Chrome", "Google Chrome"],
            ),
            (
                "Library/Application Support/Microsoft Edge",
                "Microsoft Edge",
                &["com.microsoft.edgemac", "Microsoft Edge"],
            ),
            (
                "Library/Application Support/BraveSoftware/Brave-Browser",
                "Brave",
                &["com.brave.Browser", "Brave Browser"],
            ),
            (
                "Library/Application Support/Vivaldi",
                "Vivaldi",
                &["com.vivaldi.Vivaldi", "Vivaldi"],
            ),
            (
                "Library/Application Support/Chromium",
                "Chromium",
                &["org.chromium.Chromium", "Chromium"],
            ),
            (
                "Library/Application Support/Arc/User Data",
                "Arc",
                &["company.thebrowser.Browser", "Arc"],
            ),
        ]
    } else if cfg!(windows) {
        &[
            (
                "AppData/Local/Google/Chrome/User Data",
                "Google Chrome",
                &["Google Chrome", "Chrome", "chrome"],
            ),
            (
                "AppData/Local/Microsoft/Edge/User Data",
                "Microsoft Edge",
                &["Microsoft Edge", "Edge", "msedge"],
            ),
            (
                "AppData/Local/BraveSoftware/Brave-Browser/User Data",
                "Brave",
                &["Brave", "BraveSoftware", "brave"],
            ),
            (
                "AppData/Local/Vivaldi/User Data",
                "Vivaldi",
                &["Vivaldi", "vivaldi"],
            ),
            (
                "AppData/Local/Chromium/User Data",
                "Chromium",
                &["Chromium", "chromium"],
            ),
            (
                "AppData/Roaming/Opera Software/Opera Stable",
                "Opera",
                &["Opera", "opera"],
            ),
        ]
    } else {
        &[
            (
                ".config/google-chrome",
                "Google Chrome",
                &["google-chrome", "bin:google-chrome"],
            ),
            (
                ".config/chromium",
                "Chromium",
                &["chromium", "chromium-browser", "bin:chromium"],
            ),
            (
                ".config/BraveSoftware/Brave-Browser",
                "Brave",
                &["brave-browser", "bin:brave-browser"],
            ),
            (
                ".config/microsoft-edge",
                "Microsoft Edge",
                &["microsoft-edge", "bin:microsoft-edge"],
            ),
            (
                ".config/vivaldi",
                "Vivaldi",
                &["vivaldi-stable", "bin:vivaldi"],
            ),
            (".config/opera", "Opera", &["opera", "bin:opera"]),
        ]
    }
}

/// True when this process may remove things inside `place`: a folder outside the person's
/// own often needs an administrator.
fn can_change(place: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let Ok(c) = std::ffi::CString::new(place.as_os_str().as_bytes()) else {
            return false;
        };
        // SAFETY: `c` is a valid C string for the duration of the call.
        unsafe { libc::access(c.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
    }
    #[cfg(windows)]
    {
        let _ = place;
        // SAFETY: no arguments; it only reads this process's token.
        unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 }
    }
}

/// Full Disk Access is needed on a Mac for Safari, Mail and app containers.
/// Other systems have nothing like it, so the answer there is always yes.
pub fn has_full_disk_access_in(home: &Path) -> bool {
    if cfg!(target_os = "macos") {
        std::fs::read_dir(home.join("Library/Safari")).is_ok()
    } else {
        true
    }
}

pub fn has_full_disk_access() -> bool {
    has_full_disk_access_in(&fsutil::home())
}

/// Runs a full scan. `progress` gets a short path now and then while it works.
pub fn scan(request: &ScanRequest, progress: &mut dyn FnMut(&str)) -> ScanResult {
    scan_cancellable(request, progress, &AtomicBool::new(false))
}

/// Same as [`scan`], but stops soon after `cancel` becomes true. A stopped scan
/// returns no items and `cancelled: true`, so nothing half done reaches the screen.
pub fn scan_cancellable(
    request: &ScanRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> ScanResult {
    let home = request
        .home
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(fsutil::home);
    let temp = request
        .temp_dir
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    progress(request.lang.tr(
        "Procurando apps instalados",
        "Looking for installed apps",
        "Buscando apps instaladas",
    ));
    let apps = InstalledApps::load(&request.running, &home);
    let mut s = Scanner {
        req: request,
        lang: request.lang,
        exclusions: Exclusions::new(&request.rules, &home),
        apps,
        home,
        temp,
        now: fsutil::now(),
        claimed: HashSet::new(),
        items: Vec::new(),
        progress,
        last_report: None,
        cancel,
    };
    s.phase(
        "Caches e pastas conhecidas",
        "Known caches and folders",
        "Cachés y carpetas conocidas",
    );
    s.scan_catalog();
    s.phase(
        "Pastas de projetos",
        "Project folders",
        "Carpetas de proyectos",
    );
    s.scan_developer_folders();
    s.phase(
        "Restos de apps removidos",
        "Leftovers from removed apps",
        "Restos de apps eliminadas",
    );
    if cfg!(target_os = "macos") {
        s.scan_orphans();
    } else {
        s.scan_orphans_elsewhere();
    }
    s.phase("Lixo do sistema", "System junk", "Basura del sistema");
    s.scan_system_junk();
    s.phase("Downloads", "Downloads", "Descargas");
    s.scan_downloads();
    if request.privacy {
        s.phase("Privacidade", "Privacy", "Privacidad");
        s.scan_privacy(privacy::Os::current());
    }

    if s.stopped() {
        return ScanResult {
            cancelled: true,
            ..ScanResult::default()
        };
    }
    let full_disk_access = has_full_disk_access_in(&s.home);
    let mut items = dedupe(std::mem::take(&mut s.items));
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    ScanResult {
        items,
        full_disk_access,
        cancelled: false,
    }
}

/// A Library folder where Mac apps keep things named by their bundle id, searched for the
/// leftovers of apps that are gone.
struct OrphanPlace {
    path: &'static str,
    /// What it holds, in Portuguese, English and Spanish.
    label: (&'static str, &'static str, &'static str),
    /// `Some(false)` never ticks its leftovers; `None` ticks them once they are old.
    preselect: Option<bool>,
}

/// Data, containers, WebKit and network data are never ticked on their own: they hold the
/// app's documents, logins and cookies, and the app may be on a disk we don't look at.
const MAC_ORPHAN_PLACES: [OrphanPlace; 7] = [
    OrphanPlace {
        path: "Library/Application Support",
        label: ("dados", "data", "datos"),
        preselect: Some(false),
    },
    OrphanPlace {
        path: "Library/Containers",
        label: ("contêiner", "container", "contenedor"),
        preselect: Some(false),
    },
    OrphanPlace {
        path: "Library/Caches",
        label: ("cache", "cache", "caché"),
        preselect: None,
    },
    OrphanPlace {
        path: "Library/Saved Application State",
        label: ("estado salvo", "saved state", "estado guardado"),
        preselect: None,
    },
    OrphanPlace {
        path: "Library/HTTPStorages",
        label: ("dados de rede", "network data", "datos de red"),
        preselect: Some(false),
    },
    OrphanPlace {
        path: "Library/WebKit",
        label: ("WebKit", "WebKit", "WebKit"),
        preselect: Some(false),
    },
    OrphanPlace {
        path: "Library/Logs",
        label: ("logs", "logs", "registros"),
        preselect: None,
    },
];

/// How to tag and preselect one found item.
#[derive(Default)]
struct Add<'a> {
    cache: bool,
    /// Worth a look first: never ticked on its own, never in the one-click clean.
    review: bool,
    /// One line on what it is, shown with the item.
    note: Option<&'a str>,
    app_gone: bool,
    custom_tag: Option<&'a str>,
    min_days: i64,
    preselect: Option<bool>,
    git_repo: Option<&'a Path>,
    /// The owning app, by name or bundle id, for its icon.
    app: Option<&'a str>,
    /// Listed for information only; never moved.
    read_only: bool,
}

struct Scanner<'r, 'p> {
    req: &'r ScanRequest,
    lang: Lang,
    exclusions: Exclusions,
    apps: InstalledApps,
    home: PathBuf,
    temp: PathBuf,
    now: SystemTime,
    claimed: HashSet<PathBuf>,
    items: Vec<Item>,
    progress: &'p mut dyn FnMut(&str),
    last_report: Option<Instant>,
    cancel: &'r AtomicBool,
}

impl Scanner<'_, '_> {
    fn tr(&self, pt: &'static str, en: &'static str, es: &'static str) -> &'static str {
        self.lang.tr(pt, en, es)
    }

    /// "Cache" as a tag and as the start of a name.
    fn cache_word(&self) -> &'static str {
        self.tr("Cache", "Cache", "Caché")
    }

    fn stopped(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Names the step that starts now. Not throttled, so the screen never sits on an old message.
    fn phase(&mut self, pt: &'static str, en: &'static str, es: &'static str) {
        if !self.stopped() {
            let text = self.tr(pt, en, es);
            (self.progress)(text);
            self.last_report = Some(Instant::now());
        }
    }

    fn report(&mut self, path: &Path) {
        let now = Instant::now();
        if self
            .last_report
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(80))
        {
            return;
        }
        self.last_report = Some(now);
        let text = fsutil::tilde(path, &self.home);
        (self.progress)(&text);
    }

    fn overlaps_claimed(&self, path: &Path) -> bool {
        self.claimed
            .iter()
            .any(|c| c.starts_with(path) || path.starts_with(c))
    }

    /// True when an item already listed holds `path` or sits inside it.
    fn overlaps_listed(&self, path: &Path) -> bool {
        self.items.iter().any(|item| {
            let listed = Path::new(&item.path);
            listed.starts_with(path) || path.starts_with(listed)
        })
    }

    fn add(&mut self, target: &Path, name: String, category: Category, opts: Add) {
        if self.stopped() {
            return;
        }
        let target = target.to_path_buf();
        if self.overlaps_claimed(&target)
            || self.exclusions.is_excluded(&target)
            || !fsutil::exists(&target)
        {
            return;
        }
        self.claimed.insert(target.clone());
        self.report(&target);

        let (size, newest) = fsutil::measure_until(&target, &|| self.stopped());
        self.push(target, name, category, size, newest, opts);
    }

    /// Lists a swept folder: only the entries the sweep allows count, so the size shown
    /// is what cleaning it takes.
    fn add_swept(
        &mut self,
        target: &Path,
        sweep: &Sweep,
        name: String,
        category: Category,
        opts: Add,
    ) {
        if self.stopped()
            || self.overlaps_claimed(target)
            || self.exclusions.is_excluded(target)
            || !is_real_dir(target)
        {
            return;
        }
        self.claimed.insert(target.to_path_buf());
        self.report(target);
        let entries = sweep::entries(target, sweep, self.now, &|| self.stopped());
        let entries = entries
            .into_iter()
            .filter(|e| !self.exclusions.is_excluded(&e.path));
        let (mut size, mut newest) = (0u64, None);
        for entry in entries {
            size += entry.size;
            if entry.newest.is_some_and(|n| newest.is_none_or(|m| n > m)) {
                newest = entry.newest;
            }
        }
        self.push(target.to_path_buf(), name, category, size, newest, opts);
    }

    fn push(
        &mut self,
        target: PathBuf,
        name: String,
        category: Category,
        size: u64,
        newest: Option<SystemTime>,
        opts: Add,
    ) {
        if size < MIN_SIZE || self.stopped() {
            return;
        }
        let Some(path) = fsutil::utf8_path(&target) else {
            return;
        };
        let age = fsutil::days_since(newest, self.now);
        if age < opts.min_days {
            return;
        }
        // Recent changes are left alone, except caches the app recreates anyway.
        // A folder whose app looks gone gets the same care: the app may live somewhere we don't look.
        if !opts.cache && self.req.skip_recent_days > 0 && age < self.req.skip_recent_days {
            return;
        }

        let (tag, kind) = if opts.app_gone {
            (
                self.tr("App removido", "App removed", "App eliminada")
                    .to_string(),
                TagKind::Gone,
            )
        } else if let Some(custom) = opts.custom_tag {
            (
                custom.to_string(),
                if age >= 90 {
                    TagKind::Old
                } else {
                    TagKind::Info
                },
            )
        } else if opts.cache {
            (self.cache_word().to_string(), TagKind::Cache)
        } else if age >= 30 {
            (self.lang.age(age), TagKind::Old)
        } else {
            (
                self.tr("Em uso", "In use", "En uso").to_string(),
                TagKind::Info,
            )
        };

        self.items.push(Item {
            path,
            name,
            category,
            size,
            modified: fsutil::unix_seconds(newest),
            age_days: age,
            tag,
            tag_kind: kind,
            safe_cache: opts.cache && !opts.review && !opts.read_only,
            preselect: opts
                .preselect
                .unwrap_or(opts.cache || (opts.app_gone && age >= 30) || age >= 90)
                && !opts.review
                && !opts.read_only,
            git_repo: opts.git_repo.map(|p| p.to_string_lossy().into_owned()),
            app_icon: opts.app.and_then(|a| self.apps.icon_for(a)),
            read_only: opts.read_only,
            note: opts.note.map(str::to_string),
            privacy: None,
        });
    }

    // Privacy

    /// History, cookies and recent items, listed only when the person turned it on. Each is
    /// shown however small it is and never ticked. While its browser is open it is only
    /// shown, with a note to close the browser first.
    fn scan_privacy(&mut self, os: privacy::Os) {
        for found in privacy::discover(&self.home, os) {
            self.add_privacy(found);
        }
    }

    fn add_privacy(&mut self, found: privacy::Found) {
        // Checked against what is listed, not what was looked at: a browser's folder looked
        // at as a leftover but too small to list must not hide its history.
        if self.stopped()
            || self.overlaps_listed(&found.path)
            || self.exclusions.is_excluded(&found.path)
        {
            return;
        }
        let Some(path) = fsutil::utf8_path(&found.path) else {
            return;
        };
        self.claimed.insert(found.path.clone());
        let (mut size, mut newest) = (0u64, None);
        for file in &found.files {
            let (bytes, changed) = fsutil::measure(file);
            size += bytes;
            if changed.is_some_and(|c| newest.is_none_or(|n| c > n)) {
                newest = changed;
            }
        }
        let open = found.is_open(&self.apps);
        let lang = self.lang;
        let tag = if open {
            self.tr("Aberto", "Open", "Abierto")
        } else {
            match found.kind {
                PrivacyKind::History => self.tr("Histórico", "History", "Historial"),
                PrivacyKind::Cookies => "Cookies",
                PrivacyKind::Cache => self.cache_word(),
                PrivacyKind::RecentItems => self.tr("Recentes", "Recent", "Recientes"),
            }
        };
        let note = if open {
            found.close_first(lang)
        } else {
            found.note(lang).to_string()
        };
        self.items.push(Item {
            path,
            name: found.name(lang),
            category: Category::Privacy,
            size,
            modified: fsutil::unix_seconds(newest),
            age_days: fsutil::days_since(newest, self.now),
            tag: tag.to_string(),
            tag_kind: TagKind::Info,
            safe_cache: false,
            preselect: false,
            git_repo: None,
            app_icon: found.running.first().and_then(|a| self.apps.icon_for(a)),
            read_only: open,
            note: Some(note),
            privacy: Some(found.info(lang)),
        });
    }

    // Known places

    fn scan_catalog(&mut self) {
        let roots = self.roots();
        let temp_label = self.tr("Temporário", "Temporary", "Temporal");
        for loc in catalog::locations() {
            let Some(target) = catalog::resolve(loc.path, &roots) else {
                continue;
            };
            if !fsutil::exists(&target) {
                continue;
            }
            if self.req.skip_running_apps
                && loc.cache
                && loc.apps.iter().any(|a| self.apps.is_running(a))
            {
                self.claimed.insert(target);
                continue;
            }
            // Shared places the person can't change are shown with a lock where the
            // interface can show one. The Mac app lists only what it may move.
            let read_only = loc.show_only || (loc.is_system_wide() && !can_change(&target));
            if read_only && cfg!(target_os = "macos") {
                continue;
            }
            let owner = loc.apps.iter().copied().find(|a| self.apps.has(a));
            let gone = !loc.apps.is_empty() && owner.is_none();
            let name = loc.name(self.lang).to_string();
            let opts = Add {
                cache: loc.cache,
                review: loc.review,
                note: loc.note(self.lang),
                app_gone: gone,
                app: owner,
                read_only,
                // Temporary folders: safe folders whose entries wait to age.
                custom_tag: (loc.is_safe() && loc.sweep.is_some_and(|s| s.min_age_hours > 0))
                    .then_some(temp_label),
                ..Add::default()
            };
            match &loc.sweep {
                Some(sweep) => self.add_swept(&target, sweep, name, loc.category, opts),
                None => self.add(&target, name, loc.category, opts),
            }
        }
    }

    /// Where the catalog's roots are for this scan.
    fn roots(&self) -> catalog::Roots {
        catalog::Roots::of_this_system(&self.home, &self.temp, self.req.home.is_none())
    }

    // Apps that are gone (Mac)

    fn scan_orphans(&mut self) {
        // Reading other apps' containers without Full Disk Access makes macOS ask again and again.
        let can_read_containers = has_full_disk_access_in(&self.home);
        for place in &MAC_ORPHAN_PLACES {
            let path = place.path;
            if path.ends_with("Containers") && !can_read_containers {
                continue;
            }
            let (pt, en, es) = place.label;
            let label = self.lang.tr(pt, en, es);
            for child in children(&self.home.join(path)) {
                let mut base = fsutil::file_name(&child);
                if let Some(stem) = base.strip_suffix(".savedState") {
                    base = stem.to_string();
                }
                let lower = base.to_lowercase();
                if lower.starts_with("com.apple.")
                    || lower.starts_with("group.")
                    || lower.starts_with('.')
                    || guard::is_always_kept(&self.home, &child)
                {
                    continue;
                }
                let is_id = apps::looks_like_bundle_id(&base);
                let gone = if is_id {
                    !self.apps.has_bundle_id(&base)
                } else if path.ends_with("Application Support") {
                    match catalog::app_support_owners(&base) {
                        Some(owners) => !owners.iter().any(|o| self.apps.has(o)),
                        None => false,
                    }
                } else {
                    false
                };
                if !gone {
                    continue;
                }
                let display = if is_id {
                    apps::friendly_name(&base)
                } else {
                    base.clone()
                };
                self.add(
                    &child,
                    format!("{display} ({label})"),
                    Category::Orphans,
                    // Never a "safe cache": the app may only be installed somewhere we
                    // don't look.
                    Add {
                        app_gone: true,
                        preselect: place.preselect,
                        ..Add::default()
                    },
                );
            }
        }
    }

    /// Windows and Linux: folders in the person's app data whose app is gone. Only ones
    /// the Trash may take are offered; folders shared by all users are listed read-only.
    fn scan_orphans_elsewhere(&mut self) {
        let guard = Guard::new(
            Exclusions::new(&self.req.rules, &self.home),
            &self.home,
            &self.temp,
        );
        let system_wide = self.req.home.is_none();
        for found in orphans::find(&self.home, &self.apps, system_wide) {
            let read_only = found.place.is_read_only();
            if (!read_only && !guard.allows(&found.path)) || self.apps.is_running(&found.app) {
                continue;
            }
            self.add(
                &found.path,
                found.display_name(self.lang),
                Category::Orphans,
                Add {
                    app_gone: true,
                    min_days: 30,
                    preselect: (!found.place.is_cache()).then_some(false),
                    read_only,
                    ..Add::default()
                },
            );
        }
    }

    // System junk

    fn scan_system_junk(&mut self) {
        if cfg!(target_os = "macos") {
            for child in children(&self.home.join("Library/Caches")) {
                let name = fsutil::file_name(&child);
                if name.starts_with('.') || name.to_lowercase().starts_with("com.apple.") {
                    continue;
                }
                let is_id = apps::looks_like_bundle_id(&name);
                if self.req.skip_running_apps && is_id && self.apps.is_running(&name) {
                    continue;
                }
                let display = if is_id {
                    apps::friendly_name(&name)
                } else {
                    name.clone()
                };
                self.add(
                    &child,
                    format!("{}: {display}", self.cache_word()),
                    Category::System,
                    Add {
                        cache: true,
                        app: Some(&name),
                        ..Add::default()
                    },
                );
            }
            self.scan_app_caches();
            self.scan_container_caches();
            for child in children(&self.home.join("Library/Logs")) {
                let name = fsutil::file_name(&child);
                if name.starts_with('.') {
                    continue;
                }
                let logs = self.tr("Logs", "Logs", "Registros");
                self.add(
                    &child,
                    format!("{logs}: {name}"),
                    Category::System,
                    Add {
                        cache: true,
                        custom_tag: Some(logs),
                        app: Some(&name),
                        ..Add::default()
                    },
                );
            }
        }
        self.scan_chromium_profiles();
        if !cfg!(target_os = "macos") {
            self.scan_app_caches();
            self.scan_firefox_profiles();
            self.scan_flatpak_caches();
        }
        if cfg!(windows) {
            self.scan_jetbrains_caches();
        }
        if cfg!(all(unix, not(target_os = "macos"))) {
            self.scan_xdg_cache();
        }
        if cfg!(target_os = "linux") {
            self.scan_snap_caches();
            // Asks the system's own package tools: only for this computer's home.
            if self.req.home.is_none() {
                self.scan_package_tools();
            }
        }
    }

    /// Snap apps keep a cache per revision, and one shared by all: `~/snap/<app>/<rev>/.cache`
    /// and `~/snap/<app>/common/.cache`. The `current` link points at a revision already seen.
    fn scan_snap_caches(&mut self) {
        for app in children(&self.home.join("snap")) {
            let name = fsutil::file_name(&app);
            if self.req.skip_running_apps && self.apps.is_running(&name) {
                continue;
            }
            for revision in children(&app) {
                let cache = revision.join(".cache");
                if !is_real_dir(&revision) || !is_real_dir(&cache) {
                    continue;
                }
                self.add(
                    &cache,
                    format!("{}: {name} (Snap)", self.cache_word()),
                    Category::System,
                    Add {
                        cache: true,
                        app: Some(&name),
                        ..Add::default()
                    },
                );
            }
        }
    }

    /// Old Snap revisions, unused Flatpak runtimes and what Docker could prune, listed for
    /// review with the command that frees them. Never moved: see [`linux_tools`].
    fn scan_package_tools(&mut self) {
        let places = linux_tools::Places::of_this_system(&self.home);
        for item in linux_tools::items(&linux_tools::run_tool, &places, self.lang) {
            let path = Path::new(&item.path);
            if self.stopped() || self.exclusions.is_excluded(path) || self.overlaps_claimed(path) {
                continue;
            }
            self.claimed.insert(path.to_path_buf());
            self.items.push(item);
        }
    }

    /// Chromium and Electron apps (Slack, Discord, Teams, Notion, Figma and many more) keep
    /// caches inside their own folder: Application Support on a Mac, `%APPDATA%` on
    /// Windows, `~/.config` on Linux. The app builds them again on its next launch, and an
    /// open app is left alone.
    fn scan_app_caches(&mut self) {
        let (base, extra): (&str, &[&str]) = if cfg!(target_os = "macos") {
            ("Library/Application Support", &[])
        } else if cfg!(windows) {
            // Classic Teams sits one level down.
            ("AppData/Roaming", &["AppData/Roaming/Microsoft/Teams"])
        } else {
            (".config", &[])
        };
        let mut apps = children(&self.home.join(base));
        apps.extend(extra.iter().map(|e| self.home.join(e)));
        for app in apps {
            let name = fsutil::file_name(&app);
            if name.starts_with('.')
                || name.to_lowercase().starts_with("com.apple.")
                || !is_real_dir(&app)
            {
                continue;
            }
            if self.req.skip_running_apps && self.apps.is_running(&name) {
                continue;
            }
            let display = if apps::looks_like_bundle_id(&name) {
                apps::friendly_name(&name)
            } else {
                name.clone()
            };
            self.add_app_cache_folders(&app, &display, &name);
        }
    }

    /// Each of [`APP_CACHE_FOLDERS`] found directly in `dir`, as a cache of `app`.
    fn add_app_cache_folders(&mut self, dir: &Path, display: &str, app: &str) {
        let label = self.tr("cache", "cache", "caché");
        for folder in APP_CACHE_FOLDERS {
            let target = dir.join(folder);
            if is_real_dir(&target) {
                self.add(
                    &target,
                    format!("{display}: {label}"),
                    Category::System,
                    Add {
                        cache: true,
                        app: Some(app),
                        ..Add::default()
                    },
                );
            }
        }
    }

    /// Browsers built on Chromium keep GPU, shader, code and offline-site caches in each
    /// profile and next to them. All profiles count, not only the first one.
    fn scan_chromium_profiles(&mut self) {
        for (root, browser, keys) in chromium_browsers() {
            if self.req.skip_running_apps && keys.iter().any(|k| self.apps.is_running(k)) {
                continue;
            }
            let root = self.home.join(root);
            if !is_real_dir(&root) {
                continue;
            }
            let mut places = vec![root.clone()];
            places.extend(
                children(&root)
                    .into_iter()
                    .filter(|p| is_real_dir(p) && p.join("Preferences").is_file()),
            );
            let app = keys.first().copied().unwrap_or(browser);
            for place in places {
                let display = if place == root {
                    browser.to_string()
                } else {
                    format!("{browser} ({})", fsutil::file_name(&place))
                };
                self.add_app_cache_folders(&place, &display, app);
            }
        }
    }

    /// Windows: JetBrains IDEs keep a `caches` folder per version in `%LOCALAPPDATA%`.
    /// The IDE builds it again; its settings and the Toolbox apps live elsewhere.
    fn scan_jetbrains_caches(&mut self) {
        let label = self.tr("cache", "cache", "caché");
        for ide in children(&self.home.join("AppData/Local/JetBrains")) {
            let name = fsutil::file_name(&ide);
            let caches = ide.join("caches");
            if name.eq_ignore_ascii_case("Toolbox") || !is_real_dir(&caches) {
                continue;
            }
            self.add(
                &caches,
                format!("{name}: {label}"),
                Category::Developer,
                Add {
                    cache: true,
                    ..Add::default()
                },
            );
        }
    }

    /// Apps from the App Store keep their caches inside their container. Reading other
    /// apps' containers needs Full Disk Access; without it macOS would ask again and again.
    fn scan_container_caches(&mut self) {
        if !has_full_disk_access_in(&self.home) {
            return;
        }
        let containers = self.home.join("Library/Containers");
        // Attachments Mail saved when they were opened. Mail fetches them again when needed,
        // but they may be the only copy for some accounts, so they are never preselected.
        let mail = containers.join("com.apple.mail/Data/Library/Mail Downloads");
        if is_real_dir(&mail) {
            let name = self.tr(
                "Anexos baixados pelo Mail",
                "Attachments downloaded by Mail",
                "Adjuntos descargados por Mail",
            );
            self.add(
                &mail,
                name.to_string(),
                Category::System,
                Add {
                    preselect: Some(false),
                    app: Some("com.apple.mail"),
                    ..Add::default()
                },
            );
        }
        for container in children(&containers) {
            let id = fsutil::file_name(&container);
            let lower = id.to_lowercase();
            if lower.starts_with("com.apple.") || lower.starts_with('.') {
                continue;
            }
            if self.req.skip_running_apps && self.apps.is_running(&id) {
                continue;
            }
            let caches = container.join("Data/Library/Caches");
            if is_real_dir(&caches) {
                self.add(
                    &caches,
                    format!("{}: {}", self.cache_word(), apps::friendly_name(&id)),
                    Category::System,
                    Add {
                        cache: true,
                        app: Some(&id),
                        ..Add::default()
                    },
                );
            }
        }
    }

    /// Firefox on Windows keeps its cache inside each profile folder.
    fn scan_firefox_profiles(&mut self) {
        if self.req.skip_running_apps && self.apps.is_running("firefox") {
            return;
        }
        let profiles = self.home.join("AppData/Local/Mozilla/Firefox/Profiles");
        for profile in children(&profiles) {
            let cache = profile.join("cache2");
            if is_real_dir(&cache) {
                let name = format!(
                    "Firefox: {} ({})",
                    self.tr("cache", "cache", "caché"),
                    fsutil::file_name(&profile)
                );
                self.add(
                    &cache,
                    name,
                    Category::Browsers,
                    Add {
                        app: Some("firefox"),
                        cache: true,
                        ..Add::default()
                    },
                );
            }
        }
    }

    /// Linux: by the XDG rules, `~/.cache` holds only what apps can make again. Each
    /// folder there not already listed is offered as a cache; an open app's is left alone,
    /// and so is a folder a running program talks through.
    fn scan_xdg_cache(&mut self) {
        let from_env = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && self.req.home.is_none());
        let cache = from_env.unwrap_or_else(|| self.home.join(".cache"));
        let roots = self.roots();
        let known: Vec<PathBuf> = catalog::locations()
            .iter()
            .filter_map(|loc| catalog::resolve(loc.path, &roots))
            .collect();
        for child in children(&cache) {
            let name = fsutil::file_name(&child);
            // The catalog has its own word on these (models, for one, are not caches).
            if name.starts_with('.')
                || known
                    .iter()
                    .any(|k| k.starts_with(&child) || child.starts_with(k))
            {
                continue;
            }
            let listed = self
                .items
                .iter()
                .any(|i| child.starts_with(&i.path) || Path::new(&i.path).starts_with(&child));
            if listed {
                continue;
            }
            // The removed-apps search may have looked at it and let it be (too recent to
            // call a leftover). As a cache, its age doesn't matter.
            self.claimed.remove(&child);
            if self.req.skip_running_apps && self.apps.is_running(&name) {
                continue;
            }
            if sweep::holds_live_endpoint(&child) {
                continue;
            }
            let display = if apps::looks_like_bundle_id(&name) {
                apps::friendly_name(&name)
            } else {
                name.clone()
            };
            self.add(
                &child,
                format!("{}: {display}", self.cache_word()),
                Category::System,
                Add {
                    cache: true,
                    app: Some(&name),
                    ..Add::default()
                },
            );
        }
    }

    /// Flatpak apps on Linux each get a cache folder under ~/.var/app/<id>/cache.
    fn scan_flatpak_caches(&mut self) {
        for app in children(&self.home.join(".var/app")) {
            let id = fsutil::file_name(&app);
            if self.req.skip_running_apps && self.apps.is_running(&id) {
                continue;
            }
            let cache = app.join("cache");
            if is_real_dir(&cache) {
                self.add(
                    &cache,
                    format!("{}: {}", self.cache_word(), apps::friendly_name(&id)),
                    Category::System,
                    Add {
                        cache: true,
                        app: Some(&id),
                        ..Add::default()
                    },
                );
            }
        }
    }

    // Developer folders

    fn scan_developer_folders(&mut self) {
        let raw_roots = if self.req.dev_roots.is_empty() {
            catalog::default_dev_roots()
        } else {
            self.req.dev_roots.clone()
        };
        let mut roots: Vec<PathBuf> = Vec::new();
        for raw in raw_roots {
            let p = fsutil::expand(&raw, &self.home);
            // Folder names are often the same with different case (~/Projects, ~/projects) on a
            // case-insensitive disk, so compare the real path.
            let real = std::fs::canonicalize(&p).unwrap_or(p.clone());
            if is_real_dir(&p)
                && !roots
                    .iter()
                    .any(|r| std::fs::canonicalize(r).unwrap_or(r.clone()) == real)
            {
                roots.push(p);
            }
        }
        let mut repos = Vec::new();
        let mut node_modules = Vec::new();
        for root in &roots {
            let text = fsutil::tilde(root, &self.home);
            (self.progress)(&text);
            self.walk(root, 4, &mut repos, &mut node_modules);
        }

        if git::is_available() {
            for repo in &repos {
                for wt in git::worktrees(repo) {
                    if wt.is_main || wt.is_prunable || !fsutil::exists(&wt.path) {
                        continue;
                    }
                    // A locked worktree is one its owner asked git to keep: never offered.
                    if wt.is_locked
                        || (self.req.skip_dirty_worktrees && git::has_work_to_lose(&wt.path))
                    {
                        self.claimed.insert(wt.path.clone());
                        continue;
                    }
                    let branch = wt
                        .branch
                        .as_ref()
                        .map(|b| format!(" · {b}"))
                        .unwrap_or_default();
                    let name = format!(
                        "Worktree {}{} ({})",
                        fsutil::file_name(&wt.path),
                        branch,
                        fsutil::file_name(repo)
                    );
                    self.add(
                        &wt.path,
                        name,
                        Category::Developer,
                        Add {
                            git_repo: Some(repo),
                            ..Add::default()
                        },
                    );
                }
            }
        }

        for nm in node_modules {
            let project = nm.parent().map(fsutil::file_name).unwrap_or_default();
            self.add(
                &nm,
                format!("node_modules · {project}"),
                Category::Developer,
                Add {
                    min_days: 60,
                    ..Add::default()
                },
            );
        }
    }

    fn walk(
        &self,
        dir: &Path,
        depth: u32,
        repos: &mut Vec<PathBuf>,
        node_modules: &mut Vec<PathBuf>,
    ) {
        if self.stopped() || self.exclusions.is_inside_excluded(dir) {
            return;
        }
        let list = children(dir);
        if list
            .iter()
            .any(|c| fsutil::file_name(c) == ".git" && is_real_dir(c))
        {
            repos.push(dir.to_path_buf());
        }
        for child in list.iter().filter(|c| is_real_dir(c)) {
            let name = fsutil::file_name(child);
            if name == "node_modules" {
                node_modules.push(child.clone());
                continue;
            }
            if name.starts_with('.') && name != ".claude" && name != ".worktrees" {
                continue;
            }
            if name == "Library" || name == "AppData" || name.ends_with(".app") {
                continue;
            }
            if depth > 0 {
                self.walk(child, depth - 1, repos, node_modules);
            }
        }
    }

    // Downloads

    fn scan_downloads(&mut self) {
        let installers = catalog::installer_extensions();
        let label = self.tr("Instalador antigo", "Old installer", "Instalador antiguo");
        for child in children(&self.home.join("Downloads")) {
            let name = fsutil::file_name(&child);
            if name.starts_with('.') {
                continue;
            }
            let extension = fsutil::extension(&child);
            if installers.contains(&extension.as_str()) {
                self.add(
                    &child,
                    name,
                    Category::OldFiles,
                    Add {
                        custom_tag: Some(label),
                        min_days: 14,
                        preselect: Some(!catalog::installer_may_be_the_app(&extension)),
                        ..Add::default()
                    },
                );
            } else {
                let (size, _) = fsutil::measure(&child);
                if size < 100_000_000 {
                    continue;
                }
                self.add(
                    &child,
                    name,
                    Category::OldFiles,
                    Add {
                        min_days: 180,
                        preselect: Some(false),
                        ..Add::default()
                    },
                );
            }
        }
    }
}

/// If both a folder and something inside it were found, keep only the folder.
pub fn dedupe(mut list: Vec<Item>) -> Vec<Item> {
    list.sort_by(|a, b| Path::new(&a.path).cmp(Path::new(&b.path)));
    let mut kept: Vec<Item> = Vec::new();
    for item in list {
        if let Some(last) = kept.last()
            && Path::new(&item.path).starts_with(&last.path)
        {
            continue;
        }
        kept.push(item);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    fn old_file(path: &Path, bytes: usize, days: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![1u8; bytes]).unwrap();
        let when = SystemTime::now() - Duration::from_secs(days * 86_400);
        for p in path.ancestors().take_while(|p| !p.ends_with("Library")) {
            File::open(p).unwrap().set_modified(when).unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn snap_caches_are_offered_once_each() {
        let home =
            std::env::temp_dir().join(format!("allclean-snap-caches-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let app = home.join("snap/allclean-test-app");
        for folder in ["2356/.cache", "common/.cache"] {
            std::fs::create_dir_all(app.join(folder)).unwrap();
            std::fs::write(app.join(folder).join("blob.bin"), vec![1u8; 2_000_000]).unwrap();
        }
        // Not a cache: the app's own data stays out of it.
        std::fs::write(app.join("2356/settings.json"), vec![1u8; 2_000_000]).unwrap();
        std::os::unix::fs::symlink("2356", app.join("current")).unwrap();
        let request = ScanRequest {
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(home.join("tmp").to_string_lossy().into_owned()),
            ..ScanRequest::default()
        };
        let mut found: Vec<String> = scan(&request, &mut |_| {})
            .items
            .into_iter()
            .filter(|i| i.path.contains("/snap/"))
            .map(|i| {
                assert!(i.safe_cache && !i.read_only, "{}", i.path);
                i.path
            })
            .collect();
        found.sort();
        let expected: Vec<String> = ["2356/.cache", "common/.cache"]
            .iter()
            .map(|f| app.join(f).to_string_lossy().into_owned())
            .collect();
        assert_eq!(found, expected);
        std::fs::remove_dir_all(&home).ok();
    }

    /// Runs only the Mac search for leftovers of removed apps on a fake home folder.
    fn mac_orphans(home: &Path) -> Vec<Item> {
        let request = ScanRequest {
            home: Some(home.to_string_lossy().into_owned()),
            ..ScanRequest::default()
        };
        let cancel = AtomicBool::new(false);
        let mut progress = |_: &str| {};
        let mut s = Scanner {
            req: &request,
            lang: Lang::En,
            exclusions: Exclusions::new(&[], home),
            apps: InstalledApps::default(),
            home: home.to_path_buf(),
            temp: home.join("tmp"),
            now: SystemTime::now(),
            claimed: HashSet::new(),
            items: Vec::new(),
            progress: &mut progress,
            last_report: None,
            cancel: &cancel,
        };
        s.scan_orphans();
        s.items
    }

    #[test]
    fn logins_of_removed_mac_apps_are_never_ticked() {
        let home = std::env::temp_dir().join(format!("allclean-mac-orph-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let lib = home.join("Library");
        let mb = 2_000_000;
        old_file(&lib.join("Caches/com.gone.app/cache.db"), mb, 60);
        old_file(&lib.join("WebKit/com.gone.app/WebsiteData/cookies"), mb, 60);
        old_file(
            &lib.join("HTTPStorages/com.gone.app/httpstorages.sqlite"),
            mb,
            60,
        );
        old_file(
            &lib.join("Application Support/Firefox/Profiles/a/places.sqlite"),
            mb,
            60,
        );
        let items = mac_orphans(&home);
        let ticked = |end: &str| {
            items
                .iter()
                .find(|i| i.path.ends_with(end))
                .map(|i| i.preselect)
        };
        assert_eq!(ticked("Caches/com.gone.app"), Some(true), "{items:?}");
        assert_eq!(ticked("WebKit/com.gone.app"), Some(false), "{items:?}");
        assert_eq!(
            ticked("HTTPStorages/com.gone.app"),
            Some(false),
            "{items:?}"
        );
        assert_eq!(ticked("Firefox"), None, "browser profiles are never listed");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_temp_folder_is_one_item_once_its_entries_are_old_enough() {
        let base = std::env::temp_dir().join(format!("allclean-scan-temp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let temp = base.join("tmp");
        std::fs::create_dir_all(temp.join("leftover")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(temp.join("leftover/a.bin"), vec![7u8; 2_000_000]).unwrap();
        let request = ScanRequest {
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(temp.to_string_lossy().into_owned()),
            ..ScanRequest::default()
        };
        let find_temp = |result: &ScanResult| {
            result
                .items
                .iter()
                .find(|i| Path::new(&i.path) == temp)
                .cloned()
        };

        assert!(
            find_temp(&scan(&request, &mut |_| {})).is_none(),
            "just arrived"
        );
        let two_days = Duration::from_secs(2 * 86_400);
        let later = fsutil::clock::moved_ahead(two_days, || scan(&request, &mut |_| {}));
        let _ = std::fs::remove_dir_all(&base);
        let item = find_temp(&later).expect("temp folder");
        assert_eq!(item.category, Category::System);
        assert_eq!(item.tag, "Temporary");
        assert_eq!(item.name, "Temporary files");
        assert!(item.safe_cache && item.preselect);
        assert!(item.size >= 2_000_000);
        assert!(later.items.iter().all(|i| !i.path.ends_with("leftover")));
    }
}
