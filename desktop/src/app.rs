//! The app's state and everything the user can do. Views in `ui` only read it
//! and call these methods. Slow work (scan, search, trash, update check) runs on
//! a worker thread; the UI polls for its result and never waits.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use allclean_engine::{
    Category, Item, ScanRequest, TrashRequest, TrashResult, TrashTarget, Volume, move_to_trash,
    scan_cancellable,
};
use gpui::{
    App, AppContext, Context, Entity, FocusHandle, PathPromptOptions, ScrollHandle, Subscription,
    UniformListScrollHandle, Window,
};

use crate::app_icons::AppIcons;
use crate::autostart;
use crate::i18n::{self, tr};
use crate::input::{InputEvent, TextInput};
use crate::settings::{
    Appearance, CleanupMode, Language, ScanGroup, ScanMode, ScanSummary, Settings,
};
use crate::system;
use crate::theme::Theme;
use crate::tools::admin_clean;
use crate::tools::branches::{self, Branches};
use crate::tools::deep_scan::DeepScan;
use crate::tools::disk_map::DiskMap;
use crate::tools::duplicates::Duplicates;
use crate::tools::failures::{self, Failure};
use crate::tools::large_files::LargeFiles;
use crate::tools::receipt::CleanupReceipt;
use crate::tools::startup::Startup;
use crate::tools::trashes::Trashes;
use crate::tools::uninstaller::Uninstaller;
use crate::tray::{self, Tray};
use crate::ui::chart::Slice;
use crate::update::{self, Outcome, Release};

pub const CATEGORIES: [Category; 6] = [
    Category::System,
    Category::Browsers,
    Category::Ai,
    Category::Orphans,
    Category::Developer,
    Category::OldFiles,
];

/// The categories in the sidebar: the cleanup ones, and Privacy only when it is turned on.
pub fn shown_categories(show_privacy: bool) -> Vec<Category> {
    let mut list = CATEGORIES.to_vec();
    if show_privacy {
        list.push(Category::Privacy);
    }
    list
}

const UPDATE_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// A check that failed (no network, GitHub busy) is tried again sooner.
const UPDATE_RETRY: Duration = Duration::from_secs(15 * 60);
/// How often the app looks whether a check is due.
const UPDATE_TICK: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(80);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Overview,
    Category(Category),
    LargeFiles,
    DiskMap,
    Duplicates,
    Trashes,
    Startup,
    Uninstaller,
    Branches,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SettingsTab {
    General,
    NeverDelete,
    Updates,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    All,
    Unused,
    Removed,
}

/// The part of the overview's chart the pointer is on: on the chart or on its card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChartHover {
    pub slice: Slice,
    pub from_chart: bool,
}

/// The question on screen before anything is cleaned, or before cleaning stops using the Trash.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Confirm {
    Items,
    LargeFiles,
    DiskMap,
    Duplicates,
    EmptyTrashes,
    Worktrees,
    DeleteBranches,
    PermanentMode,
    /// Removing the program open in the uninstaller.
    Uninstall,
    /// The leftovers chosen in the uninstaller.
    Leftovers,
    /// Everything ticked in every cleanup category, from the overview.
    AllChosen,
    /// Shown once, the first time the window closes while the tray icon keeps AllClean running.
    TrayNotice,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Loading,
    Loaded,
    Failed,
}

/// What a cleanup would remove: each target with its size, and the disks to open up for it.
#[derive(Default)]
pub struct CleanPlan {
    pub targets: Vec<(TrashTarget, u64)>,
    pub volumes: Vec<String>,
    /// System places only an administrator can clean, with their size: they go for good,
    /// after one password prompt.
    pub admin: Vec<(String, u64)>,
}

impl CleanPlan {
    pub fn count(&self) -> usize {
        self.targets.len() + self.admin.len()
    }

    pub fn size(&self) -> u64 {
        let admin = self.admin.iter().map(|(_, size)| size);
        self.targets.iter().map(|(_, size)| size).chain(admin).sum()
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum UpdateStatus {
    NotChecked,
    Checking,
    UpToDate,
    Available(Release),
    Failed,
}

pub struct Root {
    pub settings: Settings,
    pub page: Page,
    pub settings_tab: SettingsTab,

    pub items: Vec<Item>,
    pub selected: HashSet<String>,
    pub scanning: bool,
    pub progress: String,
    pub last_scan: Option<SystemTime>,
    pub last_scan_secs: u64,
    /// The mode of the scan whose results are on screen.
    pub last_scan_mode: ScanMode,
    pub scan_failed: bool,
    scan_generation: u64,
    scan_cancel: Option<Arc<AtomicBool>>,

    pub chart_hover: Option<ChartHover>,
    pub app_icons: AppIcons,

    pub filter: Filter,
    pub search: Entity<TextInput>,
    pub pattern: Entity<TextInput>,
    pub list_scroll: UniformListScrollHandle,
    /// The sidebar's list, so its scroll bar can be drawn.
    pub sidebar_scroll: ScrollHandle,

    pub large: LargeFiles,
    pub disk_map: DiskMap,
    pub dupes: Duplicates,
    pub trashes: Trashes,
    pub startup: Startup,
    pub uninstaller: Uninstaller,
    pub branches: Branches,
    /// The groups a full or custom scan runs after the quick results show.
    pub deep: DeepScan,
    /// Mounted disks, for the disk pickers. Read when a tool page opens.
    pub volumes: Vec<Volume>,
    pub volumes_loading: bool,
    pub trashing: bool,
    pub confirm: Option<Confirm>,
    /// Quit was asked while something was being cleaned: it happens when that ends.
    quit_pending: bool,

    pub update: UpdateStatus,
    pub update_checked: Option<SystemTime>,
    pub update_dismissed: bool,

    /// Read from the system, never from the settings file, so it can't go stale.
    pub starts_with_computer: bool,

    pub toast: Option<String>,
    toast_id: u64,
    /// What the cleanup behind the toast moved to the Trash, while its buttons can still
    /// empty it from the Trash or put it back.
    pub toast_receipt: Option<CleanupReceipt>,
    /// The toast offers "See details", the list of what the last cleanup left.
    pub toast_details: bool,
    /// What the last cleanup left where it was, and why.
    pub failures: Vec<Failure>,
    /// The list of `failures` is open.
    pub showing_failures: bool,
    pub disk: Option<(u64, u64)>,
    tray: Option<Tray>,
    /// This desktop can show a tray icon at all.
    pub tray_supported: bool,
    /// Counts icons shown, so a stale listener can't clear a newer icon.
    tray_generation: u64,
    /// The step of the first-launch presentation on screen, if it is open.
    pub tour: Option<usize>,
    pub tour_focus: FocusHandle,
    /// The window's entrance, while it plays.
    pub entrance: Option<crate::ui::entrance::Entrance>,
    pub focus: FocusHandle,
    pub dialog_focus: FocusHandle,
    /// The confirm button of the same dialog.
    pub dialog_accept: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

/// Latest progress line from a worker thread.
#[derive(Clone, Default)]
pub struct Progress(Arc<Mutex<Option<String>>>);

impl Progress {
    pub fn set(&self, message: &str) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(message.to_string());
        }
    }

    fn take(&self) -> Option<String> {
        self.0.lock().ok().and_then(|mut slot| slot.take())
    }
}

impl Root {
    pub fn new(cx: &mut Context<Self>) -> Root {
        let settings = Settings::load();
        let settings_done = settings.onboarding_done;
        i18n::set_lang(settings.language.lang());
        let search = cx.new(|cx| {
            TextInput::new(
                tr("Buscar", "Search", "Buscar"),
                tr("Buscar", "Search", "Buscar"),
                cx,
            )
            .with_leading_icon(crate::ui::icons::Icon::Search)
        });
        let pattern = cx.new(|cx| {
            TextInput::new(
                tr(
                    "Padrão de nome, ex.: *.psd",
                    "Name pattern, e.g. *.psd",
                    "Patrón de nombre, p. ej.: *.psd",
                ),
                tr("Padrão de nome", "Name pattern", "Patrón de nombre"),
                cx,
            )
        });
        let subscriptions = vec![
            cx.subscribe(&search, |this: &mut Root, _, event, cx| {
                if matches!(event, InputEvent::Changed) {
                    this.list_scroll
                        .scroll_to_item(0, gpui::ScrollStrategy::Top);
                    cx.notify();
                }
            }),
            cx.subscribe(&pattern, |this: &mut Root, _, event, cx| {
                if matches!(event, InputEvent::Submitted) {
                    this.add_pattern(cx);
                }
            }),
        ];
        let mut root = Root {
            settings,
            page: Page::Overview,
            settings_tab: SettingsTab::General,
            items: Vec::new(),
            selected: HashSet::new(),
            scanning: false,
            progress: String::new(),
            last_scan: None,
            last_scan_secs: 0,
            last_scan_mode: ScanMode::Quick,
            scan_failed: false,
            scan_generation: 0,
            scan_cancel: None,
            chart_hover: None,
            app_icons: AppIcons::default(),
            filter: Filter::All,
            search,
            pattern,
            list_scroll: UniformListScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            large: LargeFiles::default(),
            disk_map: DiskMap::default(),
            dupes: Duplicates::default(),
            trashes: Trashes::default(),
            startup: Startup::default(),
            uninstaller: Uninstaller::default(),
            branches: Branches::default(),
            deep: DeepScan::default(),
            volumes: Vec::new(),
            volumes_loading: false,
            trashing: false,
            confirm: None,
            quit_pending: false,
            update: UpdateStatus::NotChecked,
            update_checked: None,
            update_dismissed: false,
            starts_with_computer: autostart::is_enabled(),
            toast: None,
            toast_id: 0,
            toast_receipt: None,
            toast_details: false,
            failures: Vec::new(),
            showing_failures: false,
            disk: None,
            tray: None,
            tray_supported: tray::available(),
            tray_generation: 0,
            tour: (!settings_done).then_some(0),
            tour_focus: cx.focus_handle(),
            entrance: None,
            focus: cx.focus_handle(),
            dialog_focus: cx.focus_handle(),
            dialog_accept: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        root.refresh_disk();
        // The sidebar shows what the trash bins hold, so it is read up front: opening
        // the page then only refreshes a number already there instead of making it pop in.
        root.load_trashes(cx);
        root.apply_tray(cx);
        root.schedule_update_checks(cx);
        root.schedule_watch(cx);
        root
    }

    // Totals

    pub fn items_in(&self, category: Category) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |i| i.category == category)
    }

    /// The selected items of a category that may be cleaned. Read-only ones are only shown,
    /// unless a clean as administrator can take them.
    fn chosen_items(&self, category: Category) -> impl Iterator<Item = &Item> {
        self.items_in(category)
            .filter(|i| admin_clean::can_be_chosen(i) && self.selected.contains(&i.path))
    }

    /// What cleaning the category can take. Read-only items are only shown.
    /// How many items the cleanup categories hold. Privacy items are left out, as in the
    /// space figures.
    pub fn cleanup_item_count(&self) -> usize {
        self.items
            .iter()
            .filter(|i| CATEGORIES.contains(&i.category))
            .count()
    }

    pub fn total_in(&self, category: Category) -> u64 {
        crate::tools::freeable::cleanable_size(self.items_in(category))
    }

    pub fn never_scanned(&self) -> bool {
        self.last_scan.is_none()
    }

    /// Items of the open category after the filter chips and the search box.
    pub fn visible_items(&self, category: Category, cx: &App) -> Vec<Item> {
        let query = self.search.read(cx).text().to_lowercase();
        self.items_in(category)
            .filter(|i| match self.filter {
                Filter::All => true,
                Filter::Unused => i.tag_kind == allclean_engine::TagKind::Old,
                Filter::Removed => i.tag_kind == allclean_engine::TagKind::Gone,
            })
            .filter(|i| {
                query.is_empty()
                    || i.name.to_lowercase().contains(&query)
                    || i.path.to_lowercase().contains(&query)
            })
            .cloned()
            .collect()
    }

    /// Everything ticked in the cleanup categories, by category, for the overview's
    /// "review and clean" and its question.
    pub fn chosen_by_category(&self) -> Vec<(Category, usize, u64)> {
        crate::tools::freeable::chosen_by_category(&self.items, &self.selected)
    }

    pub fn chosen_in(&self, category: Category) -> (usize, u64) {
        self.chosen_items(category)
            .fold((0, 0), |(n, s), i| (n + 1, s + i.size))
    }

    /// Plays the entrance in the window that just opened, unless the system asks for less motion.
    pub fn play_entrance(&mut self, cx: &mut Context<Self>) {
        self.entrance = (!cx.reduce_motion()).then(crate::ui::entrance::Entrance::start);
        cx.notify();
    }

    /// What gets the keyboard when a window opens: the presentation, if it is showing.
    pub fn first_focus(&self) -> FocusHandle {
        if self.tour.is_some() {
            self.tour_focus.clone()
        } else {
            self.focus.clone()
        }
    }

    // Presentation

    pub fn show_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.starts_with_computer = autostart::is_enabled();
        self.tour = Some(0);
        window.focus(&self.tour_focus, cx);
        cx.notify();
    }

    /// Moves `delta` steps forward or back within the presentation.
    pub fn tour_step(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.tour else { return };
        let last = crate::ui::tour::STEPS - 1;
        self.tour = Some(index.saturating_add_signed(delta).min(last));
        window.focus(&self.tour_focus, cx);
        cx.notify();
    }

    /// Closes the presentation, finished or skipped, and keeps it closed on the next launch.
    pub fn finish_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tour = None;
        if !self.settings.onboarding_done {
            self.settings.onboarding_done = true;
            self.settings.save();
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // Navigation

    pub fn open(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.filter = Filter::All;
            self.search.update(cx, |input, cx| input.clear(cx));
            self.list_scroll
                .scroll_to_item(0, gpui::ScrollStrategy::Top);
        }
        if page == Page::Settings {
            // It may have been changed outside the app since the last look.
            self.starts_with_computer = autostart::is_enabled();
        }
        self.page = page;
        self.confirm = None;
        self.load_page(page, cx);
        cx.notify();
    }

    /// Reads what a tool page shows each time it opens, off the UI thread.
    fn load_page(&mut self, page: Page, cx: &mut Context<Self>) {
        match page {
            Page::LargeFiles | Page::DiskMap | Page::Duplicates => {
                self.refresh_disk();
                self.refresh_volumes(cx);
            }
            Page::Trashes => self.load_trashes(cx),
            Page::Startup => self.load_startup(cx),
            Page::Uninstaller => self.load_programs(cx),
            Page::Branches => self.load_branches(cx),
            _ => {}
        }
    }

    pub fn open_settings(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.settings_tab = tab;
        self.open(Page::Settings, cx);
    }

    // Scan

    /// A scan or the groups after it are running.
    pub fn scan_busy(&self) -> bool {
        self.scanning || self.deep.is_busy()
    }

    /// Scans in the mode last chosen: the quick part first, then the other groups it runs.
    pub fn scan(&mut self, cx: &mut Context<Self>) {
        if self.scan_busy() {
            return;
        }
        let mode = self.settings.scan_mode;
        let groups = mode.groups(self.settings.custom_scan).list();
        self.scan_generation += 1;
        let generation = self.scan_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scan_cancel = Some(cancel.clone());
        self.scanning = true;
        self.scan_failed = false;
        self.progress = tr("Começando…", "Starting…", "Empezando…");
        let settings = self.settings.clone();
        let started = Instant::now();

        self.run(
            cx,
            move |progress| {
                let request = ScanRequest {
                    lang: i18n::lang(),
                    rules: settings.engine_rules(),
                    skip_recent_days: settings.skip_recent_days,
                    skip_dirty_worktrees: settings.skip_dirty_worktrees,
                    skip_running_apps: settings.skip_running_apps,
                    dev_roots: settings.dev_roots.clone(),
                    running: system::running_apps(),
                    home: None,
                    temp_dir: None,
                    privacy: settings.show_privacy,
                };
                scan_cancellable(&request, &mut |m| progress.set(m), &cancel)
            },
            move |this, message, cx| {
                if this.scan_generation == generation {
                    this.progress = message;
                    cx.notify();
                }
            },
            move |this, result, cx| {
                if this.scan_generation != generation {
                    return;
                }
                this.scanning = false;
                this.scan_cancel = None;
                this.progress.clear();
                match result {
                    Some(result) if result.cancelled => {}
                    Some(result) => {
                        this.selected = result
                            .items
                            .iter()
                            .filter(|i| i.preselect && !i.read_only)
                            .map(|i| i.path.clone())
                            .collect();
                        this.items = result.items;
                        this.load_app_icons(cx);
                        this.last_scan = Some(SystemTime::now());
                        this.last_scan_secs = started.elapsed().as_secs_f64().round() as u64;
                        this.last_scan_mode = mode;
                        // Only now, so the heavy groups never hold back the quick results.
                        this.start_deep_scan(groups, started, cx);
                    }
                    None => this.scan_failed = true,
                }
                this.after_change(cx);
            },
        );
        cx.notify();
    }

    /// Stops the running scan, quick part or the groups after it. Results already
    /// found stay on screen.
    pub fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if !self.scan_busy() {
            return;
        }
        if let Some(cancel) = self.scan_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.scan_generation += 1;
        self.scanning = false;
        self.progress.clear();
        self.stop_deep_scan(cx);
        self.show_toast(
            tr(
                "Análise cancelada.",
                "Scan cancelled.",
                "Análisis cancelado.",
            ),
            cx,
        );
    }

    /// The pointer moved over the chart: onto `slice`, or off every part of it.
    pub fn hover_chart(&mut self, slice: Option<Slice>, cx: &mut Context<Self>) {
        let next = match slice {
            Some(slice) => Some(ChartHover {
                slice,
                from_chart: true,
            }),
            // Leaving the chart clears only what the chart set, not a card's hover.
            None if self.chart_hover.is_some_and(|h| h.from_chart) => None,
            None => self.chart_hover,
        };
        self.set_chart_hover(next, cx);
    }

    /// The pointer went onto or off the card of `slice`.
    pub fn hover_card(&mut self, slice: Slice, on: bool, cx: &mut Context<Self>) {
        let card = ChartHover {
            slice,
            from_chart: false,
        };
        let next = if on {
            Some(card)
        } else if self.chart_hover == Some(card) {
            None
        } else {
            self.chart_hover
        };
        self.set_chart_hover(next, cx);
    }

    fn set_chart_hover(&mut self, next: Option<ChartHover>, cx: &mut Context<Self>) {
        if self.chart_hover != next {
            self.chart_hover = next;
            cx.notify();
        }
    }

    pub fn set_selected(&mut self, path: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.selected.insert(path.to_string());
        } else {
            self.selected.remove(path);
        }
        cx.notify();
    }

    pub fn set_all(&mut self, paths: Vec<String>, on: bool, cx: &mut Context<Self>) {
        for path in paths {
            if on {
                self.selected.insert(path);
            } else {
                self.selected.remove(&path);
            }
        }
        cx.notify();
    }

    // Trash

    pub fn ask_confirm(&mut self, confirm: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let count = match confirm {
            Confirm::PermanentMode => 1,
            Confirm::Uninstall => {
                usize::from(self.uninstaller.open.is_some() && !self.uninstaller.busy())
            }
            Confirm::EmptyTrashes => self.trashes.chosen_total().0,
            Confirm::DeleteBranches => self.branches.chosen_branches().count(),
            _ => self.clean_plan(confirm).count(),
        };
        if count > 0 && !self.trashing {
            self.confirm = Some(confirm);
            // Safe choice first: Enter on the dialog cancels until the user moves focus.
            window.focus(&self.dialog_focus, cx);
            cx.notify();
        }
    }

    /// Tab and Shift+Tab. With a question on screen they only move between its two
    /// buttons, so the keyboard never reaches the page behind it.
    pub fn move_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.showing_failures {
            // The list has one button: the keyboard stays on it.
            window.focus(&self.dialog_focus, cx);
        } else if self.confirm.is_some() {
            let next = if self.dialog_focus.is_focused(window) {
                &self.dialog_accept
            } else {
                &self.dialog_focus
            };
            window.focus(next, cx);
        } else if forward {
            window.focus_next(cx);
        } else {
            window.focus_prev(cx);
        }
    }

    pub fn dismiss_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The user said yes to the question on screen.
    pub fn accept_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        window.focus(&self.focus, cx);
        match confirm {
            Confirm::PermanentMode => self.save_cleanup_mode(CleanupMode::Permanent, cx),
            Confirm::TrayNotice => window.remove_window(),
            Confirm::EmptyTrashes => self.empty_chosen_trashes(cx),
            Confirm::DeleteBranches => self.delete_chosen_branches(cx),
            Confirm::Uninstall => self.uninstall_open(cx),
            Confirm::Items
            | Confirm::AllChosen
            | Confirm::LargeFiles
            | Confirm::DiskMap
            | Confirm::Duplicates
            | Confirm::Worktrees
            | Confirm::Leftovers => self.clean(confirm, cx),
        }
    }

    /// What cleaning would remove for `confirm`: the chosen items on the page it belongs to.
    pub fn clean_plan(&self, confirm: Confirm) -> CleanPlan {
        match confirm {
            Confirm::Items => match self.page {
                Page::Category(category) => self.category_plan(category),
                _ => CleanPlan::default(),
            },
            // The cleanup categories only: Privacy is cleaned from its own page, where the
            // question says what each browser loses.
            Confirm::AllChosen => self.items_plan(self.items.iter().filter(|i| {
                CATEGORIES.contains(&i.category)
                    && admin_clean::can_be_chosen(i)
                    && self.selected.contains(&i.path)
            })),
            Confirm::LargeFiles => self.large.plan(),
            Confirm::DiskMap => self.disk_map.plan(),
            Confirm::Duplicates => self.dupes.plan(),
            Confirm::Worktrees => self.branches.plan(),
            Confirm::Leftovers => self.uninstaller.plan(),
            Confirm::EmptyTrashes
            | Confirm::DeleteBranches
            | Confirm::PermanentMode
            | Confirm::Uninstall
            | Confirm::TrayNotice => CleanPlan::default(),
        }
    }

    fn category_plan(&self, category: Category) -> CleanPlan {
        self.items_plan(self.chosen_items(category))
    }

    /// What cleaning `items` would remove, each as a target with its size. Items only an
    /// administrator can clean go apart, under `admin`.
    fn items_plan<'a>(&self, items: impl Iterator<Item = &'a Item>) -> CleanPlan {
        let (admin, own): (Vec<&Item>, Vec<&Item>) =
            items.partition(|i| admin_clean::needs_password(i));
        let targets = own
            .into_iter()
            .map(|i| {
                let target = TrashTarget {
                    path: i.path.clone(),
                    git_repo: i.git_repo.clone(),
                    // Worktrees with work not in a commit are only listed when Settings allow it.
                    changes_accepted: !self.settings.skip_dirty_worktrees,
                    privacy: i.category == Category::Privacy,
                    ..TrashTarget::default()
                };
                (target, i.size)
            })
            .collect();
        CleanPlan {
            targets,
            volumes: Vec::new(),
            admin: admin
                .into_iter()
                .map(|i| (i.path.clone(), i.size))
                .collect(),
        }
    }

    fn clean(&mut self, confirm: Confirm, cx: &mut Context<Self>) {
        let plan = self.clean_plan(confirm);
        // Only system items that need the password is still a clean.
        if plan.count() == 0 {
            cx.notify();
            return;
        }
        let sizes: Vec<(String, u64)> = plan
            .targets
            .iter()
            .map(|(t, s)| (t.path.clone(), *s))
            .chain(plan.admin.iter().cloned())
            .collect();
        let permanent = self.settings.cleanup_mode.is_permanent();
        let admin: Vec<String> = plan.admin.into_iter().map(|(path, _)| path).collect();
        let rules = self.settings.engine_rules();
        let mut request = TrashRequest {
            items: plan.targets.into_iter().map(|(t, _)| t).collect(),
            rules: rules.clone(),
            permanent,
            home: None,
            temp_dir: None,
            volumes: plan.volumes,
            running: Default::default(),
        };
        let asked = sizes.len();
        self.trashing = true;
        self.run(
            cx,
            move |_| {
                // The password first: if the person closes the prompt, nothing is cleaned.
                let admin_run = admin_clean::run(&admin, &rules);
                if admin_run.was_cancelled() {
                    return (admin_run, admin, None);
                }
                // A browser opened since the scan keeps its history and cookies.
                if request.items.iter().any(|t| t.privacy) {
                    request.running = system::running_apps();
                }
                let trashed = (!request.items.is_empty()).then(|| move_to_trash(&request));
                (admin_run, admin, trashed)
            },
            |_, _, _| {},
            move |this, result, cx| {
                this.trashing = false;
                let Some((admin_run, admin, trashed)) = result else {
                    this.show_toast(clean_message(0, asked, permanent, 0, 0), cx);
                    return;
                };
                if admin_run.was_cancelled() {
                    this.show_toast(admin_clean::cancelled_message(), cx);
                    return;
                }
                // Only this part can be emptied from the Trash or put back: the rest went for good.
                let trashed_bytes = trashed.as_ref().map_or(0, |t| t.freed_bytes(&sizes));
                let mut result = trashed.unwrap_or_default();
                admin_clean::merge(&mut result, &admin_run, &admin);
                // Files in use or changed since the scan inside a swept folder (like Temp)
                // stay, so they don't count.
                let freed = result.freed_bytes(&sizes);
                let done: HashSet<&String> = result.done.iter().collect();
                let gone = done.iter().copied().chain(result.missing.iter()).collect();
                this.forget_cleaned(&gone);
                let not_moved = result.failed.len() + result.refused.len();
                let message = if confirm == Confirm::Worktrees && !done.is_empty() {
                    with_missing(
                        branches::worktrees_message(done.len(), not_moved, permanent),
                        result.missing.len(),
                    )
                } else {
                    admin_clean::clean_toast(
                        admin_clean::Totals {
                            freed,
                            left: not_moved,
                            done: done.len(),
                            missing: result.missing.len(),
                        },
                        permanent,
                        &admin_run,
                        admin.len() == asked,
                    )
                };
                this.show_cleanup_toast(message, &result, trashed_bytes, cx);
                if confirm == Confirm::Worktrees {
                    // A branch that was checked out there may be free to delete now.
                    this.load_branches(cx);
                }
                if !permanent && !done.is_empty() {
                    // What went to the Trash now shows in the trash bins' size.
                    this.load_trashes(cx);
                }
                this.after_change(cx);
            },
        );
        cx.notify();
    }

    /// Takes what is gone off every list that showed it.
    fn forget_cleaned(&mut self, done: &HashSet<&String>) {
        self.items.retain(|i| !done.contains(&i.path));
        self.selected.retain(|p| !done.contains(p));
        self.large.forget(done);
        self.disk_map.forget(done);
        self.dupes.forget(done);
        self.branches.forget(done);
        self.uninstaller.forget(done);
    }

    // Scan mode

    /// Chooses the mode the scan buttons and the shortcut use from now on.
    pub fn set_scan_mode(&mut self, mode: ScanMode, cx: &mut Context<Self>) {
        if self.settings.scan_mode != mode {
            self.settings.scan_mode = mode;
            self.settings.save();
        }
        cx.notify();
    }

    /// Ticks or unticks a group of the custom scan.
    pub fn toggle_custom_group(&mut self, group: ScanGroup, cx: &mut Context<Self>) {
        let on = !self.settings.custom_scan.contains(group);
        self.settings.custom_scan.set(group, on);
        self.settings.save();
        cx.notify();
    }

    // Never delete

    pub fn protect(&mut self, path: &str, name: &str, cx: &mut Context<Self>) {
        let note = tr(
            &format!("Adicionado por você em {}", i18n::today()),
            &format!("Added by you on {}", i18n::today()),
            &format!("Añadido por ti el {}", i18n::today()),
        );
        self.settings.protect_path(&PathBuf::from(path), note);
        self.settings.save();
        self.items.retain(|i| i.path != path);
        self.selected.remove(path);
        self.show_toast(
            tr(
                &format!("{name} não vai mais aparecer."),
                &format!("{name} won't show up again."),
                &format!("{name} ya no aparecerá."),
            ),
            cx,
        );
        self.after_change(cx);
    }

    pub fn remove_rule(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.settings.rules.len() {
            self.settings.rules.remove(index);
            self.settings.save();
            cx.notify();
        }
    }

    pub fn restore_default_rules(&mut self, cx: &mut Context<Self>) {
        self.settings.restore_default_rules();
        self.settings.save();
        cx.notify();
    }

    pub fn add_pattern(&mut self, cx: &mut Context<Self>) {
        let text = self.pattern.read(cx).text().to_string();
        if self.settings.protect_pattern(&text) {
            self.settings.save();
            self.pattern.update(cx, |input, cx| input.clear(cx));
        }
        cx.notify();
    }

    /// Opens the system picker and adds what the user chose.
    pub fn pick_protected(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(true, cx, |this, paths, cx| {
            for path in paths {
                let note = tr(
                    &format!("Adicionado por você em {}", i18n::today()),
                    &format!("Added by you on {}", i18n::today()),
                    &format!("Añadido por ti el {}", i18n::today()),
                );
                this.settings.protect_path(&path, note);
            }
            this.settings.save();
            cx.notify();
        });
    }

    pub fn pick_dev_root(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(false, cx, |this, paths, cx| {
            for path in paths {
                this.settings.add_dev_root(&path);
            }
            this.settings.save();
            cx.notify();
        });
    }

    pub fn remove_dev_root(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.settings.dev_roots.len() {
            self.settings.dev_roots.remove(index);
            self.settings.save();
            cx.notify();
        }
    }

    fn pick_paths(
        &mut self,
        files: bool,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Root, Vec<PathBuf>, &mut Context<Root>) + 'static,
    ) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files,
            directories: true,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = answer.await {
                this.update(cx, |this, cx| done(this, paths, cx)).ok();
            }
        })
        .detach();
    }

    // Protection settings

    pub fn set_skip_days(&mut self, days: i64, cx: &mut Context<Self>) {
        self.settings.skip_recent_days = days.clamp(0, crate::settings::MAX_SKIP_DAYS);
        self.settings.save();
        cx.notify();
    }

    pub fn toggle_dirty_worktrees(&mut self, cx: &mut Context<Self>) {
        self.settings.skip_dirty_worktrees = !self.settings.skip_dirty_worktrees;
        self.settings.save();
        cx.notify();
    }

    pub fn toggle_running_apps(&mut self, cx: &mut Context<Self>) {
        self.settings.skip_running_apps = !self.settings.skip_running_apps;
        self.settings.save();
        cx.notify();
    }

    /// Shows or hides the Privacy category. Turned off, what it listed leaves every list
    /// at once; turned on, it fills in with the next scan.
    pub fn toggle_privacy(&mut self, cx: &mut Context<Self>) {
        self.settings.show_privacy = !self.settings.show_privacy;
        self.settings.save();
        if !self.settings.show_privacy {
            let paths: HashSet<String> = self
                .items_in(Category::Privacy)
                .map(|i| i.path.clone())
                .collect();
            self.items.retain(|i| i.category != Category::Privacy);
            self.selected.retain(|p| !paths.contains(p));
            if self.page == Page::Category(Category::Privacy) {
                self.open(Page::Overview, cx);
            }
        }
        cx.notify();
    }

    /// What the chosen privacy items take away, one sentence each, for the question before
    /// they go: which browser signs you out of every site, which history is erased.
    pub fn privacy_losses(&self) -> Vec<String> {
        let mut losses: Vec<String> = Vec::new();
        for item in self.chosen_items(Category::Privacy) {
            if let Some(info) = &item.privacy
                && !losses.contains(&info.loss)
            {
                losses.push(info.loss.clone());
            }
        }
        losses
    }

    // Cleanup mode

    /// Going back to the Trash is always safe. Deleting forever is asked once more first.
    pub fn set_cleanup_mode(
        &mut self,
        mode: CleanupMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.cleanup_mode == mode {
            return;
        }
        match mode {
            CleanupMode::Trash => self.save_cleanup_mode(mode, cx),
            CleanupMode::Permanent => self.ask_confirm(Confirm::PermanentMode, window, cx),
        }
    }

    fn save_cleanup_mode(&mut self, mode: CleanupMode, cx: &mut Context<Self>) {
        self.settings.cleanup_mode = mode;
        self.settings.save();
        cx.notify();
    }

    // Settings

    pub fn set_appearance(
        &mut self,
        appearance: Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.appearance = appearance;
        self.settings.save();
        Theme::refresh(appearance, window, cx);
        cx.notify();
    }

    /// Switches the language right away. Items already found keep their names until the next scan.
    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        if self.settings.language == language {
            return;
        }
        self.settings.language = language;
        self.settings.save();
        i18n::set_lang(language.lang());
        self.search.update(cx, |input, cx| {
            input.set_hint(
                tr("Buscar", "Search", "Buscar"),
                tr("Buscar", "Search", "Buscar"),
                cx,
            )
        });
        self.pattern.update(cx, |input, cx| {
            input.set_hint(
                tr(
                    "Padrão de nome, ex.: *.psd",
                    "Name pattern, e.g. *.psd",
                    "Patrón de nombre, p. ej.: *.psd",
                ),
                tr("Padrão de nome", "Name pattern", "Patrón de nombre"),
                cx,
            )
        });
        // The tray menu is built once, so build it again in the new language.
        if self.tray.is_some() {
            self.tray = None;
            self.apply_tray(cx);
        }
        cx.notify();
    }

    pub fn toggle_tray(&mut self, cx: &mut Context<Self>) {
        if !self.tray_supported {
            return;
        }
        self.settings.show_tray = !self.settings.show_tray;
        self.settings.save();
        self.apply_tray(cx);
        cx.notify();
    }

    pub fn toggle_start_with_computer(&mut self, cx: &mut Context<Self>) {
        let wanted = !self.starts_with_computer;
        if let Err(error) = autostart::set_enabled(wanted) {
            crate::log::line(&format!(
                "could not change start with the computer: {error}"
            ));
            self.show_toast(
                tr(
                    "Não deu para mudar isso agora.",
                    "Couldn't change that right now.",
                    "No se pudo cambiar eso ahora.",
                ),
                cx,
            );
        }
        self.starts_with_computer = autostart::is_enabled();
        cx.notify();
    }

    // Quitting

    /// Something on disk is being moved or deleted: a cleanup, emptying the trash bins,
    /// or deleting branches.
    pub fn writing(&self) -> bool {
        self.trashing || self.trashes.emptying || self.branches.deleting
    }

    /// Quits now, or as soon as the cleanup under way ends, so nothing is left half done.
    pub fn request_quit(&mut self, cx: &mut Context<Self>) {
        match quit_step(self.writing(), self.quit_pending) {
            QuitStep::Now => cx.quit(),
            QuitStep::Wait => {
                self.quit_pending = true;
                self.show_toast(
                    tr(
                        "O AllClean fecha assim que a limpeza terminar.",
                        "AllClean will quit as soon as the cleanup ends.",
                        "AllClean se cerrará en cuanto termine la limpieza.",
                    ),
                    cx,
                );
            }
            QuitStep::AlreadyWaiting => {}
        }
    }

    /// Quits if a quit was waiting for the work that just ended.
    fn quit_if_waiting(&mut self, cx: &mut Context<Self>) {
        if self.quit_pending && !self.writing() {
            cx.quit();
        }
    }

    pub fn tray_running(&self) -> bool {
        self.tray.is_some()
    }

    /// Asked by the window before it closes. With the tray icon on, the first close says once
    /// that AllClean keeps running there, and the window closes from that notice. Every
    /// other close goes ahead.
    pub fn window_may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.tray_running() || !self.settings.take_tray_notice() {
            return true;
        }
        self.settings.save();
        self.showing_failures = false;
        self.confirm = Some(Confirm::TrayNotice);
        window.focus(&self.dialog_accept, cx);
        cx.notify();
        false
    }

    pub fn toggle_update_checks(&mut self, cx: &mut Context<Self>) {
        self.settings.check_for_updates = !self.settings.check_for_updates;
        self.settings.save();
        if self.settings.check_for_updates {
            // Turned on: look now instead of at the next scheduled check.
            self.check_for_update(cx);
        }
        cx.notify();
    }

    // Updates

    pub fn check_for_update(&mut self, cx: &mut Context<Self>) {
        if self.update == UpdateStatus::Checking {
            return;
        }
        self.update = UpdateStatus::Checking;
        self.run(
            cx,
            |_| update::check(),
            |_, _, _| {},
            |this, result, cx| {
                this.update = match result.flatten() {
                    Some(Outcome::UpToDate) => UpdateStatus::UpToDate,
                    Some(Outcome::Available(release)) => UpdateStatus::Available(release),
                    None => UpdateStatus::Failed,
                };
                this.update_checked = Some(SystemTime::now());
                cx.notify();
            },
        );
        cx.notify();
    }

    pub fn available_release(&self) -> Option<&Release> {
        match &self.update {
            UpdateStatus::Available(release) => Some(release),
            _ => None,
        }
    }

    /// Opens the release page. Only pages already checked to be this
    /// repository's releases on github.com get here.
    pub fn open_release(&self, cx: &mut Context<Self>) {
        if let Some(release) = self.available_release()
            && update::is_trusted_release_page(&release.page)
        {
            cx.open_url(&release.page);
        }
    }

    /// Checks at launch and then whenever [`update_due`] says so.
    fn schedule_update_checks(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let alive = this
                    .update(cx, |this, cx| {
                        if this.settings.check_for_updates
                            && update_due(&this.update, this.update_checked, SystemTime::now())
                        {
                            this.check_for_update(cx);
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
                cx.background_executor().timer(UPDATE_TICK).await;
            }
        })
        .detach();
    }

    // Tray

    fn apply_tray(&mut self, cx: &mut Context<Self>) {
        if !self.settings.show_tray {
            self.tray = None;
            return;
        }
        if self.tray.is_some() {
            return;
        }
        let Some((tray, events)) = Tray::start(self.tray_summary()) else {
            return;
        };
        self.tray = Some(tray);
        self.tray_generation += 1;
        let generation = self.tray_generation;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                if this.upgrade().is_none() {
                    return;
                }
                let mut open = false;
                loop {
                    match events.try_recv() {
                        Ok(tray::Event::Open) => open = true,
                        Ok(tray::Event::Quit) => {
                            // Waits for a cleanup under way; the icon stays until then.
                            let _ = this.update(cx, |this, cx| this.request_quit(cx));
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            // The icon went away, so closing the window must quit again.
                            let _ = this.update(cx, |this, _| {
                                if this.tray_generation == generation {
                                    this.tray = None;
                                }
                            });
                            return;
                        }
                    }
                }
                if open {
                    cx.update(crate::show_window);
                }
            }
        })
        .detach();
    }

    /// What cleaning would take now, without the scan groups, or the last one saved.
    fn tray_summary(&self) -> Option<String> {
        let current = (!self.never_scanned()).then(|| self.freeable().tray());
        tray::summary(current, self.settings.last_scan)
    }

    // Shared

    pub(crate) fn after_change(&mut self, cx: &mut Context<Self>) {
        self.refresh_disk();
        self.totals_changed();
        cx.notify();
    }

    /// Keeps the tray and the saved summary in step with what is on screen.
    pub(crate) fn totals_changed(&mut self) {
        self.remember_scan();
        if let Some(tray) = &self.tray {
            tray.set_summary(self.tray_summary());
        }
    }

    /// Saves this session's total, so the tray can show it after the next start.
    fn remember_scan(&mut self) {
        let Some(scanned) = self.last_scan else {
            return;
        };
        let summary = ScanSummary {
            total: self.freeable().tray(),
            scanned_at: scanned
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
        };
        if self.settings.last_scan != Some(summary) {
            self.settings.last_scan = Some(summary);
            self.settings.save();
        }
    }

    fn refresh_disk(&mut self) {
        self.disk = system::disk_space(&allclean_engine::fsutil::home());
    }

    pub fn show_toast(&mut self, message: String, cx: &mut Context<Self>) {
        self.put_toast(message, false, None, cx);
    }

    /// The toast after a cleanup. When something stayed, it offers "See details", which
    /// lists each item that stayed and why. When things went to the Trash, it offers to
    /// empty from the Trash just those, or to put them back; `trashed_bytes` is the space
    /// they take.
    fn show_cleanup_toast(
        &mut self,
        message: String,
        result: &TrashResult,
        trashed_bytes: u64,
        cx: &mut Context<Self>,
    ) {
        self.failures = failures::of(result);
        let details = !self.failures.is_empty();
        let receipt = result.receipt.clone().map(|receipt| CleanupReceipt {
            receipt,
            bytes: trashed_bytes,
        });
        self.put_toast(message, details, receipt, cx);
    }

    fn put_toast(
        &mut self,
        message: String,
        details: bool,
        receipt: Option<CleanupReceipt>,
        cx: &mut Context<Self>,
    ) {
        self.toast_id += 1;
        let id = self.toast_id;
        let buttons = usize::from(details) + if receipt.is_some() { 2 } else { 0 };
        let time = failures::toast_time(&message, buttons);
        self.toast = Some(message);
        self.toast_details = details;
        self.toast_receipt = receipt;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(time).await;
            this.update(cx, |this, cx| {
                if this.toast_id == id {
                    this.toast = None;
                    this.toast_details = false;
                    this.toast_receipt = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Opens the list of what the last cleanup left, from the toast's button.
    pub fn open_failures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toast = None;
        self.toast_details = false;
        self.toast_receipt = None;
        self.showing_failures = true;
        window.focus(&self.dialog_focus, cx);
        cx.notify();
    }

    pub fn close_failures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.showing_failures = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Runs `work` on its own thread. `progress` gets the latest line now and then;
    /// `done` gets the result, or None if the work panicked.
    pub(crate) fn run<R: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&Progress) -> R + Send + 'static,
        progress: impl Fn(&mut Root, String, &mut Context<Root>) + 'static,
        done: impl FnOnce(&mut Root, Option<R>, &mut Context<Root>) + 'static,
    ) {
        let shared = Progress::default();
        let (tx, rx) = mpsc::channel();
        let worker = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("allclean-work".into())
            .spawn(move || {
                let _ = tx.send(work(&worker));
            });
        let mut done = Some(done);
        if spawned.is_err() {
            if let Some(done) = done.take() {
                done(self, None, cx);
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;
                if let Some(message) = shared.take()
                    && this
                        .update(cx, |this, cx| progress(this, message, cx))
                        .is_err()
                {
                    return;
                }
                let result = match rx.try_recv() {
                    Ok(result) => Some(result),
                    Err(TryRecvError::Disconnected) => None,
                    Err(TryRecvError::Empty) => continue,
                };
                if let Some(done) = done.take() {
                    this.update(cx, |this, cx| {
                        done(this, result, cx);
                        this.quit_if_waiting(cx);
                    })
                    .ok();
                }
                return;
            }
        })
        .detach();
    }
}

/// Whether the update check should run again: 6 hours after the last answer, or 15 minutes
/// after a check that failed.
fn update_due(status: &UpdateStatus, checked: Option<SystemTime>, now: SystemTime) -> bool {
    let wait = match status {
        UpdateStatus::Checking => return false,
        UpdateStatus::Failed => UPDATE_RETRY,
        _ => UPDATE_EVERY,
    };
    // A clock moved back past the last check counts as due, so checks never stop.
    checked.is_none_or(|at| now.duration_since(at).map_or(true, |since| since >= wait))
}

/// What a request to quit does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuitStep {
    Now,
    /// Wait for the cleanup under way, and say so.
    Wait,
    /// Already waiting: say nothing again.
    AlreadyWaiting,
}

fn quit_step(writing: bool, pending: bool) -> QuitStep {
    match (writing, pending) {
        (false, _) => QuitStep::Now,
        (true, false) => QuitStep::Wait,
        (true, true) => QuitStep::AlreadyWaiting,
    }
}

/// The toast after a cleanup: how much went, and how many items stayed.
pub fn clean_message(
    bytes: u64,
    left: usize,
    permanent: bool,
    changed: usize,
    missing: usize,
) -> String {
    let size = i18n::bytes(bytes);
    let mut message = if changed == 0 {
        tr(
            "Nenhum item foi removido.",
            "Nothing was removed.",
            "No se quitó ningún elemento.",
        )
    } else if permanent {
        tr(
            &format!("Exclusão permanente concluída (≈ {size})."),
            &format!("Permanent deletion finished (≈ {size})."),
            &format!("Borrado permanente completado (≈ {size})."),
        )
    } else {
        tr(
            &format!("≈ {size} foram para a Lixeira. O espaço volta quando você esvaziá-la."),
            &format!(
                "≈ {size} moved to the {}. The space comes back when you empty it.",
                trash_name_en()
            ),
            &format!(
                "≈ {size} se movieron a la {}. El espacio vuelve al vaciarla.",
                trash_name_es()
            ),
        )
    };
    if left > 0 {
        message.push(' ');
        message.push_str(&not_cleaned(left, permanent));
    }
    with_missing(message, missing)
}

/// "1 item não pôde ser movido." / "3 itens não puderam ser movidos.", in every language.
fn not_cleaned(left: usize, permanent: bool) -> String {
    match (left == 1, permanent) {
        (true, true) => tr(
            "1 item não pôde ser apagado.",
            "1 item couldn't be deleted.",
            "1 elemento no se pudo borrar.",
        ),
        (true, false) => tr(
            "1 item não pôde ser movido.",
            "1 item couldn't be moved.",
            "1 elemento no se pudo mover.",
        ),
        (false, true) => tr(
            &format!("{left} itens não puderam ser apagados."),
            &format!("{left} items couldn't be deleted."),
            &format!("{left} elementos no se pudieron borrar."),
        ),
        (false, false) => tr(
            &format!("{left} itens não puderam ser movidos."),
            &format!("{left} items couldn't be moved."),
            &format!("{left} elementos no se pudieron mover."),
        ),
    }
}

fn with_missing(mut message: String, missing: usize) -> String {
    if missing == 1 {
        message.push(' ');
        message.push_str(&tr(
            "1 item já não estava no local.",
            "1 item was already missing.",
            "1 elemento ya no estaba en su ubicación.",
        ));
    } else if missing > 1 {
        message.push(' ');
        message.push_str(&tr(
            &format!("{missing} itens já não estavam no local."),
            &format!("{missing} items were already missing."),
            &format!("{missing} elementos ya no estaban en su ubicación."),
        ));
    }
    message
}

/// "Recycle Bin" on Windows, "Trash" elsewhere. Portuguese says "Lixeira" on both.
pub fn trash_name_en() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

/// "Papelera de reciclaje" on Windows, "Papelera" elsewhere.
pub fn trash_name_es() -> &'static str {
    if cfg!(windows) {
        "Papelera de reciclaje"
    } else {
        "Papelera"
    }
}

/// The title of the page that lists every trash: "Recycle Bins" on Windows.
pub fn trash_bins_title() -> String {
    if cfg!(windows) {
        tr("Lixeiras", "Recycle Bins", "Papeleras de reciclaje")
    } else {
        tr("Lixeiras", "Trash bins", "Papeleras")
    }
}

/// What Windows and Linux desktops call the programs that open at sign-in.
pub fn uninstaller_title() -> String {
    tr("Desinstalar apps", "Uninstall apps", "Desinstalar apps")
}

pub fn startup_title() -> String {
    tr(
        "Aplicativos de inicialização",
        "Startup apps",
        "Aplicaciones de inicio",
    )
}

pub fn trash_name() -> String {
    tr("Lixeira", trash_name_en(), trash_name_es())
}

pub fn file_manager() -> String {
    if cfg!(windows) {
        tr(
            "Explorador de Arquivos",
            "File Explorer",
            "Explorador de archivos",
        )
    } else {
        tr(
            "gerenciador de arquivos",
            "file manager",
            "administrador de archivos",
        )
    }
}

pub fn category_title(category: Category) -> String {
    match category {
        Category::System => tr("Lixo do sistema", "System junk", "Basura del sistema"),
        Category::Browsers => tr("Navegadores", "Browsers", "Navegadores"),
        Category::Ai => tr("Ferramentas de IA", "AI tools", "Herramientas de IA"),
        Category::Orphans => tr("Apps removidos", "Removed apps", "Apps eliminadas"),
        Category::Developer => tr("Desenvolvimento", "Developer", "Desarrollo"),
        Category::OldFiles => tr("Arquivos antigos", "Old files", "Archivos antiguos"),
        Category::Privacy => tr("Privacidade", "Privacy", "Privacidad"),
    }
}

pub fn category_subtitle(category: Category) -> String {
    match category {
        Category::System => tr(
            "Caches de apps, logs e arquivos temporários.",
            "App caches, logs and temporary files.",
            "Cachés de apps, registros y archivos temporales.",
        ),
        Category::Browsers => tr(
            "Cache dos navegadores. Favoritos, senhas e histórico ficam.",
            "Browser caches. Bookmarks, passwords and history stay.",
            "Cachés de los navegadores. Los marcadores, las contraseñas y el historial se quedan.",
        ),
        Category::Ai => tr(
            "Modelos, caches e pastas de ferramentas de IA que ficaram para trás.",
            "Models, caches and folders left behind by AI tools.",
            "Modelos, cachés y carpetas que dejaron atrás las herramientas de IA.",
        ),
        Category::Orphans => tr(
            "Pastas de apps que não estão mais instalados.",
            "Folders from apps that are no longer installed.",
            "Carpetas de apps que ya no están instaladas.",
        ),
        Category::Developer => tr(
            "Worktrees velhas, node_modules parados e caches de pacotes e editores.",
            "Stale worktrees, idle node_modules, package and editor caches.",
            "Worktrees viejos, node_modules sin uso y cachés de paquetes y editores.",
        ),
        Category::OldFiles => tr(
            "Instaladores e arquivos grandes esquecidos em Downloads.",
            "Installers and big forgotten files in Downloads.",
            "Instaladores y archivos grandes olvidados en Descargas.",
        ),
        Category::Privacy => tr(
            "Histórico, cookies e itens recentes. Nada vem marcado, e senhas e favoritos sempre ficam.",
            "History, cookies and recent items. Nothing comes ticked, and passwords and bookmarks always stay.",
            "Historial, cookies y elementos recientes. Nada viene marcado, y las contraseñas y los marcadores siempre se quedan.",
        ),
    }
}

/// The page a scan group fills, which its sidebar row and overview card open.
pub fn group_page(group: ScanGroup) -> Page {
    match group {
        ScanGroup::LargeFiles => Page::LargeFiles,
        ScanGroup::Duplicates => Page::Duplicates,
        ScanGroup::Branches => Page::Branches,
    }
}

pub fn group_icon(group: ScanGroup) -> crate::ui::icons::Icon {
    use crate::ui::icons::Icon;
    match group {
        ScanGroup::LargeFiles => Icon::FileLarge,
        ScanGroup::Duplicates => Icon::Copy,
        ScanGroup::Branches => Icon::GitBranch,
    }
}

pub fn category_icon(category: Category) -> crate::ui::icons::Icon {
    use crate::ui::icons::Icon;
    match category {
        Category::System => Icon::Trash,
        Category::Browsers => Icon::Globe,
        Category::Ai => Icon::Sparkles,
        Category::Orphans => Icon::AppDashed,
        Category::Developer => Icon::Hammer,
        Category::OldFiles => Icon::History,
        Category::Privacy => Icon::EyeOff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn privacy_shows_in_the_sidebar_only_when_turned_on() {
        assert!(!shown_categories(false).contains(&Category::Privacy));
        assert_eq!(shown_categories(false), CATEGORIES.to_vec());
        assert_eq!(shown_categories(true).last(), Some(&Category::Privacy));
        // Never part of the overview's chart or the scan animation, which count space.
        assert!(!CATEGORIES.contains(&Category::Privacy));
    }

    #[test]
    fn clean_message_counts_what_stayed() {
        let message = clean_message(2_000_000, 0, false, 1, 0);
        assert!(message.contains("2 MB"));
        assert!(clean_message(0, 3, false, 0, 0).contains('3'));
    }

    #[test]
    fn missing_items_are_not_reported_as_moved() {
        let message = clean_message(2_000_000, 0, false, 0, 3);
        assert!(message.contains('3'), "{message}");
        assert!(!message.contains("2 MB"), "{message}");
        assert!(!message.contains('≈'), "{message}");
    }

    #[test]
    fn one_item_left_is_never_counted_in_plural() {
        // Other tests switch the language, so check the plural in every language.
        for permanent in [false, true] {
            let message = clean_message(0, 1, permanent, 0, 0);
            for plural in ["1 itens", "1 items", "1 elementos"] {
                assert!(!message.contains(plural), "{message}");
            }
            assert!(message.contains('1'), "{message}");
        }
    }

    #[test]
    fn a_failed_update_check_is_tried_again_sooner() {
        let at = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let later = |minutes: u64| at + Duration::from_secs(minutes * 60);
        assert!(update_due(&UpdateStatus::NotChecked, None, at));
        assert!(!update_due(&UpdateStatus::Failed, Some(at), later(14)));
        assert!(update_due(&UpdateStatus::Failed, Some(at), later(15)));
        assert!(!update_due(&UpdateStatus::UpToDate, Some(at), later(15)));
        assert!(update_due(&UpdateStatus::UpToDate, Some(at), later(6 * 60)));
        assert!(!update_due(&UpdateStatus::Checking, None, later(6 * 60)));
    }

    #[test]
    fn quitting_waits_for_a_cleanup_under_way() {
        assert_eq!(quit_step(false, false), QuitStep::Now);
        assert_eq!(quit_step(true, false), QuitStep::Wait);
        assert_eq!(quit_step(true, true), QuitStep::AlreadyWaiting);
        assert_eq!(quit_step(false, true), QuitStep::Now);
    }

    #[test]
    fn successful_trash_totals_are_estimates() {
        assert!(clean_message(2_000_000, 0, false, 1, 0).contains('≈'));
    }

    #[test]
    fn clean_message_never_mentions_the_trash_when_deleting_forever() {
        // Other tests switch the language, so check the Trash's name in every language.
        let message = clean_message(2_000_000, 1, true, 1, 0);
        for trash in ["Lixeira", "Trash", "Recycle Bin", "Papelera"] {
            assert!(!message.contains(trash), "{message}");
        }
        assert!(
            clean_message(2_000_000, 0, false, 1, 0) != clean_message(2_000_000, 0, true, 1, 0)
        );
    }
}
