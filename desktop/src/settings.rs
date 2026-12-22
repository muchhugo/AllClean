//! Settings saved as JSON in the user's config folder
//! (~/.config/AllClean on Linux, %APPDATA%\AllClean on Windows).

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use allclean_engine::{Lang, Rule, RuleKind, catalog};
use serde::{Deserialize, Serialize};

use crate::i18n::{self, tr};

/// A settings file bigger than this is not ours.
const MAX_FILE_BYTES: u64 = 1_000_000;
const MAX_RULES: usize = 2_000;
pub const MAX_SKIP_DAYS: i64 = 90;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn title(self) -> String {
        match self {
            Appearance::System => tr("Automático", "Automatic", "Automático"),
            Appearance::Light => tr("Claro", "Light", "Claro"),
            Appearance::Dark => tr("Escuro", "Dark", "Oscuro"),
        }
    }
}

/// What happens to what the user cleans. Moving to the Trash is the default and can be undone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CleanupMode {
    #[default]
    Trash,
    Permanent,
}

impl CleanupMode {
    pub const ALL: [CleanupMode; 2] = [CleanupMode::Trash, CleanupMode::Permanent];

    pub fn is_permanent(self) -> bool {
        self == CleanupMode::Permanent
    }

    pub fn title(self) -> String {
        match self {
            CleanupMode::Trash => tr(
                "Mover para a Lixeira",
                &format!("Move to the {}", crate::app::trash_name_en()),
                &format!("Mover a la {}", crate::app::trash_name_es()),
            ),
            CleanupMode::Permanent => tr(
                "Apagar para sempre",
                "Delete forever",
                "Borrar para siempre",
            ),
        }
    }
}

/// How much a scan looks at. The quick part (caches and junk) always runs; the other
/// groups run after its results show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Quick,
    #[default]
    Full,
    Custom,
}

impl ScanMode {
    pub const ALL: [ScanMode; 3] = [ScanMode::Quick, ScanMode::Full, ScanMode::Custom];

    /// The groups that run after the quick part, `custom` being the ones the user ticked.
    pub fn groups(self, custom: ScanGroups) -> ScanGroups {
        match self {
            ScanMode::Quick => ScanGroups::NONE,
            ScanMode::Full => ScanGroups::ALL,
            ScanMode::Custom => custom,
        }
    }

    /// The name on the mode picker.
    pub fn title(self) -> String {
        match self {
            ScanMode::Quick => tr("Rápida", "Quick", "Rápido"),
            ScanMode::Full => tr("Completa", "Full", "Completo"),
            ScanMode::Custom => tr("Personalizada", "Custom", "Personalizado"),
        }
    }

    /// The scan by its kind, as the summary under the total says it.
    pub fn scan_name(self) -> String {
        match self {
            ScanMode::Quick => tr("análise rápida", "quick scan", "análisis rápido"),
            ScanMode::Full => tr("análise completa", "full scan", "análisis completo"),
            ScanMode::Custom => tr(
                "análise personalizada",
                "custom scan",
                "análisis personalizado",
            ),
        }
    }

    /// One line on what the mode looks at and how long it takes.
    pub fn detail(self) -> String {
        match self {
            ScanMode::Quick => tr(
                "Caches, lixo e restos de apps. Leva poucos segundos.",
                "Caches, junk and app leftovers. Takes a few seconds.",
                "Cachés, basura y restos de apps. Tarda pocos segundos.",
            ),
            ScanMode::Full => tr(
                "Tudo da rápida, mais arquivos grandes, duplicados e branches. Pode levar alguns minutos.",
                "Everything in quick, plus large files, duplicates and branches. May take a few minutes.",
                "Todo lo del rápido, más archivos grandes, duplicados y ramas. Puede tardar unos minutos.",
            ),
            ScanMode::Custom => tr(
                "Caches e lixo sempre entram. Escolha o que mais olhar:",
                "Caches and junk always run. Choose what else to look at:",
                "Las cachés y la basura siempre entran. Elige qué más revisar:",
            ),
        }
    }
}

/// A part of a scan beyond caches and junk. Each one fills its own page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScanGroup {
    Branches,
    LargeFiles,
    Duplicates,
}

impl ScanGroup {
    /// In the order they run: the quickest first, so its result shows soonest.
    pub const ALL: [ScanGroup; 3] = [
        ScanGroup::Branches,
        ScanGroup::LargeFiles,
        ScanGroup::Duplicates,
    ];

    /// In the order the sidebar and the overview list them.
    pub const SHOWN: [ScanGroup; 3] = [
        ScanGroup::LargeFiles,
        ScanGroup::Duplicates,
        ScanGroup::Branches,
    ];

    pub fn title(self) -> String {
        match self {
            ScanGroup::LargeFiles => tr("Arquivos grandes", "Large files", "Archivos grandes"),
            ScanGroup::Duplicates => tr("Duplicados", "Duplicates", "Duplicados"),
            ScanGroup::Branches => tr(
                "Branches e worktrees",
                "Branches and worktrees",
                "Ramas y worktrees",
            ),
        }
    }
}

/// Which groups a custom scan runs, saved as one switch each so a newer or older
/// settings file never breaks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanGroups {
    pub large_files: bool,
    pub duplicates: bool,
    pub branches: bool,
}

impl Default for ScanGroups {
    fn default() -> Self {
        ScanGroups::ALL
    }
}

impl ScanGroups {
    pub const ALL: ScanGroups = ScanGroups {
        large_files: true,
        duplicates: true,
        branches: true,
    };
    pub const NONE: ScanGroups = ScanGroups {
        large_files: false,
        duplicates: false,
        branches: false,
    };

    pub fn contains(self, group: ScanGroup) -> bool {
        match group {
            ScanGroup::LargeFiles => self.large_files,
            ScanGroup::Duplicates => self.duplicates,
            ScanGroup::Branches => self.branches,
        }
    }

    pub fn set(&mut self, group: ScanGroup, on: bool) {
        match group {
            ScanGroup::LargeFiles => self.large_files = on,
            ScanGroup::Duplicates => self.duplicates = on,
            ScanGroup::Branches => self.branches = on,
        }
    }

    /// The groups to run, in the order they run.
    pub fn list(self) -> Vec<ScanGroup> {
        ScanGroup::ALL
            .into_iter()
            .filter(|g| self.contains(*g))
            .collect()
    }
}

/// The language the app speaks. `System` follows the system language, like the Mac app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    En,
    Es,
    Pt,
}

impl Language {
    pub const ALL: [Language; 4] = [Language::System, Language::En, Language::Es, Language::Pt];

    /// Each language is written in itself, so anyone can find theirs.
    pub fn title(self) -> String {
        match self {
            Language::System => tr("Sistema", "System", "Sistema"),
            Language::En => "English".into(),
            Language::Es => "Español".into(),
            Language::Pt => "Português".into(),
        }
    }

    /// The language to use, or `None` to follow the system.
    pub fn lang(self) -> Option<Lang> {
        match self {
            Language::System => None,
            Language::En => Some(Lang::En),
            Language::Es => Some(Lang::Es),
            Language::Pt => Some(Lang::Pt),
        }
    }
}

/// One "never delete" entry, as shown in the list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleEntry {
    pub kind: RuleKind,
    pub value: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub is_default: bool,
}

impl RuleEntry {
    /// The note in the language on screen. A built-in rule's note was saved in the
    /// language of its day, so it is looked up again; the person's own notes stay as written.
    pub fn shown_note(&self) -> String {
        if !self.is_default {
            return self.note.clone();
        }
        catalog::default_rules(i18n::lang())
            .into_iter()
            .find(|r| r.kind == self.kind && r.value == self.value)
            .map_or_else(|| self.note.clone(), |r| r.note)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub rules: Vec<RuleEntry>,
    pub skip_recent_days: i64,
    pub skip_dirty_worktrees: bool,
    pub skip_running_apps: bool,
    pub dev_roots: Vec<String>,
    pub appearance: Appearance,
    pub language: Language,
    pub show_tray: bool,
    pub check_for_updates: bool,
    pub cleanup_mode: CleanupMode,
    /// The first-launch presentation was seen or skipped.
    pub onboarding_done: bool,
    /// The mode last chosen, which the scan button and its shortcut use.
    #[serde(deserialize_with = "scan_mode_or_default")]
    pub scan_mode: ScanMode,
    /// The groups ticked for a custom scan.
    pub custom_scan: ScanGroups,
    /// What the last scan found, so the tray has something to say after a restart.
    #[serde(deserialize_with = "summary_or_none")]
    pub last_scan: Option<ScanSummary>,
    /// Shows the Privacy category (history, cookies, recent items). Off unless turned on.
    pub show_privacy: bool,
    /// A notification when the disk is getting full. On by default: it only speaks once
    /// per episode, when little is left (see `allclean_engine::space_watch`).
    pub low_space_alert: bool,
    /// The alert for the episode going on was already posted.
    pub low_space_alerted: bool,
    /// A reminder to scan, a week after the last scan. Off by default.
    pub scan_reminder: bool,
    /// When the last reminder was posted, or the reminder turned on (seconds since 1970).
    pub last_reminder: Option<u64>,
    /// The notice that closing the window keeps AllClean in the tray was shown once.
    pub tray_notice_shown: bool,
}

/// The total a scan left to free, and when that scan ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanSummary {
    /// Bytes cleaning would take, without the scan groups, as the tray shows them.
    pub total: u64,
    /// Seconds since 1970.
    pub scanned_at: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            rules: default_rules(),
            skip_recent_days: 7,
            skip_dirty_worktrees: true,
            skip_running_apps: true,
            dev_roots: catalog::default_dev_roots(),
            appearance: Appearance::System,
            language: Language::System,
            show_tray: true,
            check_for_updates: true,
            cleanup_mode: CleanupMode::Trash,
            onboarding_done: false,
            scan_mode: ScanMode::Full,
            custom_scan: ScanGroups::ALL,
            last_scan: None,
            show_privacy: false,
            low_space_alert: true,
            low_space_alerted: false,
            scan_reminder: false,
            last_reminder: None,
            tray_notice_shown: false,
        }
    }
}

pub fn default_rules() -> Vec<RuleEntry> {
    catalog::default_rules(i18n::lang())
        .into_iter()
        .map(|r| RuleEntry {
            kind: r.kind,
            value: r.value,
            note: r.note,
            is_default: true,
        })
        .collect()
}

pub fn file_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("AllClean").join("settings.json"))
}

impl Settings {
    /// Reads the saved settings. A missing file gives the defaults; a broken one is
    /// set aside as settings.json.broken so the user's list is never silently lost.
    pub fn load() -> Settings {
        let Some(path) = file_path() else {
            return Settings::default();
        };
        match read_limited(&path) {
            Ok(Some(text)) => match serde_json::from_str::<Settings>(&text) {
                Ok(settings) => settings.sanitized(),
                Err(error) => {
                    crate::log::line(&format!("settings unreadable, using defaults: {error}"));
                    let _ = fs::rename(&path, path.with_extension("json.broken"));
                    Settings::default()
                }
            },
            Ok(None) => Settings::default(),
            Err(error) => {
                crate::log::line(&format!("settings unreadable, using defaults: {error}"));
                Settings::default()
            }
        }
    }

    /// Writes to a temporary file first, so a crash never leaves half a file.
    pub fn save(&self) {
        let Some(path) = file_path() else { return };
        if let Err(error) = write_atomic(&path, self) {
            crate::log::line(&format!("could not save settings: {error}"));
        }
    }

    /// True the first time the window closes to the tray, so the notice shows once.
    /// Marks it shown, ready to be saved.
    pub fn take_tray_notice(&mut self) -> bool {
        !std::mem::replace(&mut self.tray_notice_shown, true)
    }

    fn sanitized(mut self) -> Settings {
        self.skip_recent_days = self.skip_recent_days.clamp(0, MAX_SKIP_DAYS);
        self.rules.retain(|r| !r.value.trim().is_empty());
        self.rules.truncate(MAX_RULES);
        self.dev_roots.retain(|r| !r.trim().is_empty());
        self.dev_roots.truncate(MAX_RULES);
        self
    }

    /// The rules in the form the engine takes.
    pub fn engine_rules(&self) -> Vec<Rule> {
        self.rules
            .iter()
            .map(|r| Rule {
                kind: r.kind,
                value: r.value.clone(),
                note: String::new(),
            })
            .collect()
    }

    /// Adds a folder or file to "never delete". Returns false if it was there already.
    pub fn protect_path(&mut self, path: &Path, note: String) -> bool {
        let value = tilde(path);
        if self
            .rules
            .iter()
            .any(|r| r.kind == RuleKind::Path && r.value == value)
        {
            return false;
        }
        self.rules.push(RuleEntry {
            kind: RuleKind::Path,
            value,
            note,
            is_default: false,
        });
        true
    }

    pub fn protect_pattern(&mut self, pattern: &str) -> bool {
        let value = pattern.trim();
        if value.is_empty()
            || self
                .rules
                .iter()
                .any(|r| r.kind == RuleKind::Pattern && r.value == value)
        {
            return false;
        }
        self.rules.push(RuleEntry {
            kind: RuleKind::Pattern,
            value: value.to_string(),
            note: tr(
                "Padrão de nome, vale em qualquer pasta",
                "Name pattern, applies anywhere",
                "Patrón de nombre, vale en cualquier carpeta",
            ),
            is_default: false,
        });
        true
    }

    pub fn restore_default_rules(&mut self) {
        for rule in default_rules() {
            if !self.rules.iter().any(|r| r.value == rule.value) {
                self.rules.push(rule);
            }
        }
    }

    pub fn add_dev_root(&mut self, path: &Path) {
        let value = tilde(path);
        if !self.dev_roots.contains(&value) {
            self.dev_roots.push(value);
        }
    }
}

/// A mode this version doesn't know, saved by a newer one, reads as the default (full) scan
/// instead of setting the whole file aside.
fn scan_mode_or_default<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<ScanMode, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// A summary that can't be read is dropped instead of setting the whole file aside.
fn summary_or_none<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<ScanSummary>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn read_limited(path: &Path) -> std::io::Result<Option<String>> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut text = String::new();
    file.take(MAX_FILE_BYTES).read_to_string(&mut text)?;
    Ok(Some(text))
}

fn write_atomic(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, text)?;
    fs::rename(&temp, path)
}

/// Writes a path under the home folder as "~/…", like the Mac app.
pub fn tilde(path: &Path) -> String {
    allclean_engine::fsutil::tilde(path, &allclean_engine::fsutil::home())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_notes_follow_the_language_on_screen() {
        let mut entry = default_rules().remove(0);
        entry.note = "a note from another language".into();
        assert_ne!(entry.shown_note(), entry.note);
        entry.is_default = false;
        assert_eq!(entry.shown_note(), "a note from another language");
    }

    #[test]
    fn broken_values_are_clamped() {
        let s: Settings = serde_json::from_str(
            r#"{"skipRecentDays": 9999, "rules": [{"kind":"path","value":"  "}]}"#,
        )
        .unwrap();
        let s = s.sanitized();
        assert_eq!(s.skip_recent_days, MAX_SKIP_DAYS);
        assert!(s.rules.is_empty());
    }

    #[test]
    fn language_is_saved_and_defaults_to_the_system() {
        let s: Settings = serde_json::from_str(r#"{"language": "es"}"#).unwrap();
        assert_eq!(s.language, Language::Es);
        assert_eq!(s.language.lang(), Some(Lang::Es));
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.language, Language::System);
        assert_eq!(s.language.lang(), None);
    }

    #[test]
    fn the_privacy_cleanup_stays_off_unless_turned_on() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(!s.show_privacy);
        assert!(!Settings::default().show_privacy);
        let s: Settings = serde_json::from_str(r#"{"showPrivacy": true}"#).unwrap();
        assert!(s.show_privacy);
    }

    #[test]
    fn cleanup_goes_to_the_trash_unless_chosen() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.cleanup_mode, CleanupMode::Trash);
        let s: Settings = serde_json::from_str(r#"{"cleanupMode": "permanent"}"#).unwrap();
        assert!(s.cleanup_mode.is_permanent());
        let saved = serde_json::to_string(&s).unwrap();
        assert!(saved.contains(r#""cleanupMode":"permanent""#));
    }

    #[test]
    fn the_presentation_shows_until_it_is_seen() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(!s.onboarding_done);
        let s: Settings = serde_json::from_str(r#"{"onboardingDone": true}"#).unwrap();
        assert!(s.onboarding_done);
    }

    #[test]
    fn scans_start_full_and_remember_the_custom_groups() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.scan_mode, ScanMode::Full);
        assert_eq!(s.scan_mode.groups(s.custom_scan), ScanGroups::ALL);
        let s: Settings =
            serde_json::from_str(r#"{"scanMode": "custom", "customScan": {"duplicates": false}}"#)
                .unwrap();
        assert_eq!(s.scan_mode, ScanMode::Custom);
        assert_eq!(
            s.scan_mode.groups(s.custom_scan).list(),
            [ScanGroup::Branches, ScanGroup::LargeFiles]
        );
        let saved = serde_json::to_string(&s).unwrap();
        assert!(saved.contains(r#""scanMode":"custom""#), "{saved}");
    }

    #[test]
    fn a_scan_mode_from_a_newer_version_reads_as_full() {
        let s: Settings = serde_json::from_str(r#"{"scanMode": "deep"}"#).unwrap();
        assert_eq!(s.scan_mode, ScanMode::Full);
        assert_eq!(ScanMode::Full.groups(ScanGroups::NONE), ScanGroups::ALL);
    }

    #[test]
    fn the_last_scan_is_kept_and_a_broken_one_is_dropped() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.last_scan, None);
        let s = Settings {
            last_scan: Some(ScanSummary {
                total: 3_000_000_000,
                scanned_at: 1_800_000_000,
            }),
            ..Settings::default()
        };
        let saved = serde_json::to_string(&s).unwrap();
        let read: Settings = serde_json::from_str(&saved).unwrap();
        assert_eq!(read.last_scan, s.last_scan);
        let read: Settings =
            serde_json::from_str(r#"{"lastScan": "soon", "showTray": false}"#).unwrap();
        assert_eq!(read.last_scan, None);
        assert!(!read.show_tray);
    }

    #[test]
    fn the_tray_notice_shows_only_once() {
        // Settings from before the notice existed have not shown it yet.
        let mut s: Settings = serde_json::from_str(r#"{"showTray": true}"#).unwrap();
        assert!(s.take_tray_notice());
        assert!(!s.take_tray_notice());
        let saved = serde_json::to_string(&s).unwrap();
        let mut read: Settings = serde_json::from_str(&saved).unwrap();
        assert!(!read.take_tray_notice(), "{saved}");
    }

    #[test]
    fn patterns_are_not_added_twice() {
        let mut s = Settings::default();
        assert!(s.protect_pattern(" *.psd "));
        assert!(!s.protect_pattern("*.psd"));
        assert!(!s.protect_pattern("   "));
    }
}
