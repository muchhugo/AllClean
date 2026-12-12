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
use crate::guard::Guard;
use crate::l10n::Lang;
use crate::model::{Category, Item, ScanRequest, ScanResult, TagKind};
use crate::options::Exclusions;
use crate::orphans;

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
        now: SystemTime::now(),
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

/// How to tag and preselect one found item.
#[derive(Default)]
struct Add<'a> {
    cache: bool,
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
        if size < MIN_SIZE || self.stopped() {
            return;
        }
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
            path: target.to_string_lossy().into_owned(),
            name,
            category,
            size,
            modified: fsutil::unix_seconds(newest),
            age_days: age,
            tag,
            tag_kind: kind,
            safe_cache: opts.cache,
            preselect: opts
                .preselect
                .unwrap_or(opts.cache || (opts.app_gone && age >= 30) || age >= 90)
                && !opts.read_only,
            git_repo: opts.git_repo.map(|p| p.to_string_lossy().into_owned()),
            app_icon: opts.app.and_then(|a| self.apps.icon_for(a)),
            read_only: opts.read_only,
        });
    }

    // Known places

    fn scan_catalog(&mut self) {
        for loc in catalog::locations() {
            let target = fsutil::expand(loc.path, &self.home);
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
            let owner = loc.apps.iter().copied().find(|a| self.apps.has(a));
            let gone = !loc.apps.is_empty() && owner.is_none();
            let name = loc.name(self.lang).to_string();
            self.add(
                &target,
                name,
                loc.category,
                Add {
                    cache: loc.cache,
                    app_gone: gone,
                    app: owner,
                    ..Add::default()
                },
            );
        }
    }

    // Apps that are gone (Mac)

    fn scan_orphans(&mut self) {
        let places: [(&str, &str, &str, &str, bool); 7] = [
            (
                "Library/Application Support",
                "dados",
                "data",
                "datos",
                false,
            ),
            (
                "Library/Containers",
                "contêiner",
                "container",
                "contenedor",
                false,
            ),
            ("Library/Caches", "cache", "cache", "caché", true),
            (
                "Library/Saved Application State",
                "estado salvo",
                "saved state",
                "estado guardado",
                true,
            ),
            (
                "Library/HTTPStorages",
                "dados de rede",
                "network data",
                "datos de red",
                true,
            ),
            ("Library/WebKit", "WebKit", "WebKit", "WebKit", true),
            ("Library/Logs", "logs", "logs", "registros", true),
        ];
        // Reading other apps' containers without Full Disk Access makes macOS ask again and again.
        let can_read_containers = has_full_disk_access_in(&self.home);
        for (path, pt, en, es, safe) in places {
            if path.ends_with("Containers") && !can_read_containers {
                continue;
            }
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
                    // Never a "safe cache": WebKit and network data hold logins, and the
                    // app may only be installed somewhere we don't look.
                    Add {
                        app_gone: true,
                        preselect: if safe { None } else { Some(false) },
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
        if !cfg!(target_os = "macos") {
            self.scan_firefox_profiles();
            self.scan_flatpak_caches();
        }
        // The per-user temporary folder. Only things untouched for 3+ days.
        let temp_label = self.tr("Temporário", "Temporary", "Temporal");
        for child in children(&self.temp.clone()) {
            let name = fsutil::file_name(&child);
            if name.starts_with('.') || name.starts_with("com.apple") {
                continue;
            }
            self.add(
                &child,
                format!("{temp_label}: {name}"),
                Category::System,
                Add {
                    cache: true,
                    custom_tag: Some(temp_label),
                    min_days: 3,
                    ..Add::default()
                },
            );
        }
    }

    /// Chromium and Electron apps (Slack, Discord, Teams, Notion, Figma and many more) keep
    /// caches inside their own folder in Application Support. The app builds them again on
    /// its next launch, and an open app is left alone.
    fn scan_app_caches(&mut self) {
        let label = self.tr("cache", "cache", "caché");
        for app in children(&self.home.join("Library/Application Support")) {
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
            for folder in APP_CACHE_FOLDERS {
                let target = app.join(folder);
                if is_real_dir(&target) {
                    self.add(
                        &target,
                        format!("{display}: {label}"),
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
                    if self.req.skip_dirty_worktrees && git::has_uncommitted_changes(&wt.path) {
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
            if installers.contains(&fsutil::extension(&child).as_str()) {
                self.add(
                    &child,
                    name,
                    Category::OldFiles,
                    Add {
                        custom_tag: Some(label),
                        min_days: 14,
                        preselect: Some(true),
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
