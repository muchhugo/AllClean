//! The programs Windows lists in Settings, read from the registry's Uninstall keys.
//!
//! The reading of each key is kept apart from the registry itself ([`UninstallKeys`]), so
//! it is tested on every system with keys made up in the test.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::command::{self, Launch};
use super::{Program, ProgramKind, ProgramScope, Removal};
use crate::orphans::KnownApps;
use crate::startup::windows::expand;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hive {
    CurrentUser,
    LocalMachine,
}

/// Which copy of a key: 64-bit Windows keeps one for 32-bit programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View {
    Default,
    Bits64,
    Bits32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RegValue {
    Text(String),
    Number(u32),
}

/// One key under `...\CurrentVersion\Uninstall`, with its values by lowercase name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RawEntry {
    pub hive: Hive,
    pub view: View,
    pub key: String,
    pub values: HashMap<String, RegValue>,
}

impl RawEntry {
    fn text(&self, name: &str) -> Option<&str> {
        match self.values.get(&name.to_ascii_lowercase())? {
            RegValue::Text(text) => Some(text.trim()).filter(|t| !t.is_empty()),
            RegValue::Number(_) => None,
        }
    }

    fn number(&self, name: &str) -> Option<u32> {
        match self.values.get(&name.to_ascii_lowercase())? {
            RegValue::Number(n) => Some(*n),
            RegValue::Text(text) => text.trim().parse().ok(),
        }
    }

    fn id(&self) -> String {
        let hive = match self.hive {
            Hive::CurrentUser => "hkcu",
            Hive::LocalMachine => "hklm",
        };
        let view = match self.view {
            View::Default => "default",
            View::Bits64 => "64",
            View::Bits32 => "32",
        };
        format!("win:{hive}:{view}:{}", self.key)
    }
}

/// Where the Uninstall keys come from: the registry, or a test.
pub(crate) trait UninstallKeys {
    /// Every key, from HKCU, then HKLM's 64-bit and 32-bit copies.
    fn entries(&self) -> Vec<RawEntry>;
}

/// A program, and what starts its uninstaller when it can be started safely.
pub(crate) struct Found {
    pub program: Program,
    pub launch: Option<Launch>,
}

/// Release types of Windows updates, which are not programs of their own.
const UPDATE_TYPES: &[&str] = &["update", "hotfix", "security update", "service pack"];

/// The programs worth listing, each once.
pub(crate) fn programs(
    keys: &dyn UninstallKeys,
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<Program> {
    let mut seen = HashSet::new();
    let mut list: Vec<Program> = keys
        .entries()
        .iter()
        .filter_map(|entry| read(entry, env))
        .map(|found| found.program)
        // One program written to two keys (two views, or user and machine) shows once.
        .filter(|p| {
            seen.insert((
                p.name.to_lowercase(),
                p.version.clone(),
                p.publisher.clone(),
            ))
        })
        .collect();
    list.sort_by_key(|p| p.name.to_lowercase());
    list
}

/// The program with this id, read again from the keys as they are now.
pub(crate) fn find(
    keys: &dyn UninstallKeys,
    id: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<Found> {
    keys.entries()
        .iter()
        .filter(|entry| entry.id() == id)
        .find_map(|entry| read(entry, env))
}

/// Names of everything in the Uninstall keys, hidden parts and updates included, for the
/// rule that never offers a folder something installed could own.
pub(crate) fn known_apps(
    keys: &dyn UninstallKeys,
    env: &dyn Fn(&str) -> Option<String>,
) -> KnownApps {
    let mut known = KnownApps::default();
    for entry in keys.entries() {
        if !command::is_guid(&entry.key) {
            known.add(&entry.key);
        }
        for field in ["DisplayName", "Publisher"] {
            if let Some(text) = entry.text(field) {
                known.add(text);
            }
        }
        if let Some(location) = install_location(&entry, env) {
            for part in location.components().rev().take(2) {
                known.add(&part.as_os_str().to_string_lossy());
            }
        }
        if let Some(stem) = icon_path(&entry, env).as_deref().and_then(Path::file_stem) {
            known.add(&stem.to_string_lossy());
        }
    }
    known
}

/// A key as a program, unless it is a hidden part, an update, can't be removed, or has
/// nothing to remove it with.
fn read(entry: &RawEntry, env: &dyn Fn(&str) -> Option<String>) -> Option<Found> {
    let name = entry.text("DisplayName")?.to_string();
    if is_hidden(entry) {
        return None;
    }
    let uninstall = entry
        .text("UninstallString")
        .or_else(|| entry.text("QuietUninstallString"));
    let msi_key = entry.number("WindowsInstaller") == Some(1) && command::is_guid(&entry.key);
    let launch = match uninstall.map(|line| command::parse(line, env)) {
        Some(Ok(launch)) => Some(launch),
        // A Windows Installer product is removed by its key when its line can't be read.
        _ if msi_key => Some(Launch::Msi {
            product: entry.key.to_ascii_uppercase(),
        }),
        Some(Err(_)) => None,
        None => return None,
    };
    let program = Program {
        id: entry.id(),
        name,
        publisher: entry.text("Publisher").map(str::to_string),
        version: entry.text("DisplayVersion").map(str::to_string),
        size: entry
            .number("EstimatedSize")
            .map_or(0, |kb| u64::from(kb) * 1024),
        icon: icon_path(entry, env)
            .filter(|p| matches!(extension(p).as_str(), "exe" | "ico"))
            .map(|p| p.to_string_lossy().into_owned()),
        kind: ProgramKind::Windows,
        scope: match entry.hive {
            Hive::CurrentUser => ProgramScope::User,
            Hive::LocalMachine => ProgramScope::System,
        },
        location: install_location(entry, env).map(|p| p.to_string_lossy().into_owned()),
        launcher: None,
        package_id: None,
        removal: if launch.is_some() {
            Removal::Uninstaller
        } else {
            Removal::Settings
        },
    };
    Some(Found { program, launch })
}

/// Parts of another program, Windows updates, and programs that say they can't be removed.
fn is_hidden(entry: &RawEntry) -> bool {
    let key = entry.key.to_ascii_lowercase();
    let is_kb = key
        .strip_prefix("kb")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()));
    entry.number("SystemComponent") == Some(1)
        || entry.number("NoRemove") == Some(1)
        || entry.text("ParentKeyName").is_some()
        || entry
            .text("ReleaseType")
            .is_some_and(|t| UPDATE_TYPES.contains(&t.to_ascii_lowercase().as_str()))
        || is_kb
}

/// `InstallLocation`, without quotes or a trailing backslash.
fn install_location(entry: &RawEntry, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let raw = expand(entry.text("InstallLocation")?, env);
    let clean = raw.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    (!clean.is_empty()).then(|| PathBuf::from(clean))
}

/// `DisplayIcon` is a file, sometimes quoted, often with `,<index>` after it.
fn icon_path(entry: &RawEntry, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let raw = expand(entry.text("DisplayIcon")?, env);
    let file = raw.split(',').next()?.trim().trim_matches('"');
    (!file.is_empty()).then(|| PathBuf::from(file))
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// The registry itself.
#[cfg(windows)]
pub(crate) struct SystemKeys;

#[cfg(windows)]
impl UninstallKeys for SystemKeys {
    fn entries(&self) -> Vec<RawEntry> {
        use crate::winreg::{self, Key, Root, Value};

        const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        let mut entries = Vec::new();
        for (hive, view) in [
            (Hive::CurrentUser, View::Default),
            (Hive::LocalMachine, View::Bits64),
            (Hive::LocalMachine, View::Bits32),
        ] {
            let root = match hive {
                Hive::CurrentUser => Root::CurrentUser,
                Hive::LocalMachine => Root::LocalMachine,
            };
            let reg_view = match view {
                View::Default => winreg::View::Default,
                View::Bits64 => winreg::View::Bits64,
                View::Bits32 => winreg::View::Bits32,
            };
            let Some(uninstall) = Key::open(root, UNINSTALL, reg_view) else {
                continue;
            };
            for key in uninstall.subkeys() {
                // A name with a separator would open another key than the one listed.
                if key.contains(['\\', '/']) {
                    continue;
                }
                let Some(program) = Key::open(root, &format!(r"{UNINSTALL}\{key}"), reg_view)
                else {
                    continue;
                };
                let values = program
                    .values()
                    .into_iter()
                    .filter_map(|(name, value)| {
                        let value = match value {
                            Value::Text(text) => RegValue::Text(text),
                            Value::Number(n) => RegValue::Number(n),
                            _ => return None,
                        };
                        Some((name.to_ascii_lowercase(), value))
                    })
                    .collect();
                entries.push(RawEntry {
                    hive,
                    view,
                    key,
                    values,
                });
            }
        }
        entries
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Keys made up in a test.
    pub(crate) struct FakeKeys(pub Vec<RawEntry>);

    impl UninstallKeys for FakeKeys {
        fn entries(&self) -> Vec<RawEntry> {
            self.0.clone()
        }
    }

    pub(crate) fn entry(hive: Hive, key: &str, values: &[(&str, &str)]) -> RawEntry {
        RawEntry {
            hive,
            view: if hive == Hive::CurrentUser {
                View::Default
            } else {
                View::Bits64
            },
            key: key.into(),
            values: values
                .iter()
                .map(|(name, value)| {
                    let value = match value.strip_prefix("dword:") {
                        Some(n) => RegValue::Number(n.parse().unwrap()),
                        None => RegValue::Text(value.to_string()),
                    };
                    (name.to_ascii_lowercase(), value)
                })
                .collect(),
        }
    }

    pub(crate) fn no_env(_: &str) -> Option<String> {
        None
    }

    const GUID: &str = "{23170F69-40C1-2702-2301-000001000000}";

    fn sample() -> FakeKeys {
        FakeKeys(vec![
            entry(
                Hive::LocalMachine,
                "7-Zip",
                &[
                    ("DisplayName", "7-Zip 23.01 (x64)"),
                    ("Publisher", "Igor Pavlov"),
                    ("DisplayVersion", "23.01"),
                    (
                        "UninstallString",
                        r#""C:\Program Files\7-Zip\Uninstall.exe""#,
                    ),
                    ("InstallLocation", r"C:\Program Files\7-Zip\"),
                    ("DisplayIcon", r#""C:\Program Files\7-Zip\7zFM.exe",0"#),
                    ("EstimatedSize", "dword:5632"),
                ],
            ),
            entry(
                Hive::CurrentUser,
                "Discord",
                &[
                    ("DisplayName", "Discord"),
                    (
                        "UninstallString",
                        r#""C:\Users\a\AppData\Local\Discord\Update.exe" --uninstall"#,
                    ),
                ],
            ),
            entry(
                Hive::LocalMachine,
                GUID,
                &[
                    ("DisplayName", "Old Tool"),
                    ("UninstallString", "MsiExec.exe /I{garbage}"),
                    ("WindowsInstaller", "dword:1"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "Evil",
                &[
                    ("DisplayName", "Evil"),
                    ("UninstallString", r"cmd.exe /c rd /s /q C:\Users"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "Part",
                &[
                    ("DisplayName", "Runtime part"),
                    ("UninstallString", r"C:\x\u.exe"),
                    ("SystemComponent", "dword:1"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "Child",
                &[
                    ("DisplayName", "Office language pack"),
                    ("UninstallString", r"C:\x\u.exe"),
                    ("ParentKeyName", "Office"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "KB5005463",
                &[
                    ("DisplayName", "Update for Windows"),
                    ("UninstallString", r"C:\x\u.exe"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "Hotfix",
                &[
                    ("DisplayName", "A hotfix"),
                    ("UninstallString", r"C:\x\u.exe"),
                    ("ReleaseType", "Hotfix"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "Locked",
                &[
                    ("DisplayName", "Locked"),
                    ("UninstallString", r"C:\x\u.exe"),
                    ("NoRemove", "dword:1"),
                ],
            ),
            entry(
                Hive::LocalMachine,
                "NoName",
                &[("UninstallString", r"C:\x\u.exe")],
            ),
            entry(
                Hive::LocalMachine,
                "NoCommand",
                &[("DisplayName", "No command")],
            ),
        ])
    }

    #[test]
    fn programs_are_read_from_their_keys() {
        let list = programs(&sample(), &no_env);
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["7-Zip 23.01 (x64)", "Discord", "Evil", "Old Tool"]
        );

        let zip = &list[0];
        assert_eq!(zip.id, "win:hklm:64:7-Zip");
        assert_eq!(zip.publisher.as_deref(), Some("Igor Pavlov"));
        assert_eq!(zip.version.as_deref(), Some("23.01"));
        assert_eq!(zip.size, 5632 * 1024);
        assert_eq!(zip.location.as_deref(), Some(r"C:\Program Files\7-Zip"));
        assert_eq!(
            zip.icon.as_deref(),
            Some(r"C:\Program Files\7-Zip\7zFM.exe")
        );
        assert_eq!(zip.scope, ProgramScope::System);
        assert_eq!(zip.removal, Removal::Uninstaller);

        let discord = &list[1];
        assert_eq!(discord.scope, ProgramScope::User);
        assert_eq!(discord.id, "win:hkcu:default:Discord");
    }

    #[test]
    fn unsafe_lines_are_left_to_windows_settings() {
        let keys = sample();
        let evil = find(&keys, "win:hklm:64:Evil", &no_env).unwrap();
        assert_eq!(evil.program.removal, Removal::Settings);
        assert_eq!(evil.launch, None);

        // An MSI product whose line can't be read is removed by its key.
        let old = find(&keys, &format!("win:hklm:64:{GUID}"), &no_env).unwrap();
        assert_eq!(
            old.launch,
            Some(Launch::Msi {
                product: GUID.into()
            })
        );

        let zip = find(&keys, "win:hklm:64:7-Zip", &no_env).unwrap();
        assert_eq!(
            zip.launch,
            Some(Launch::Program {
                path: r"C:\Program Files\7-Zip\Uninstall.exe".into(),
                args: String::new()
            })
        );
        assert!(find(&keys, "win:hklm:32:7-Zip", &no_env).is_none());
        assert!(find(&keys, "win:hklm:64:Part", &no_env).is_none());
    }

    #[test]
    fn the_same_program_in_two_views_shows_once() {
        let mut keys = sample();
        let mut copy = keys.0[0].clone();
        copy.view = View::Bits32;
        keys.0.push(copy);
        let list = programs(&keys, &no_env);
        assert_eq!(
            list.iter().filter(|p| p.name.starts_with("7-Zip")).count(),
            1
        );
    }

    #[test]
    fn hidden_parts_still_count_as_installed() {
        let known = known_apps(&sample(), &no_env);
        assert!(known.matches("Runtime part"));
        assert!(known.matches("7-Zip"));
        assert!(known.matches("Igor Pavlov"));
        assert!(!known.matches("Unrelated Game"));
    }
}
