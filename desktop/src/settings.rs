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
    fn patterns_are_not_added_twice() {
        let mut s = Settings::default();
        assert!(s.protect_pattern(" *.psd "));
        assert!(!s.protect_pattern("*.psd"));
        assert!(!s.protect_pattern("   "));
    }
}
