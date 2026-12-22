//! What starts with the computer, and turning one item on or off.
//!
//! Nothing is ever deleted here. Turning an item off is always reversible and done
//! the way the system itself does it: `launchctl disable` on a Mac (and `bootout`, so the
//! agent stops now), the StartupApproved values Task Manager writes on Windows, and on
//! Linux a `Hidden=true` override in `~/.config/autostart` or `systemctl --user disable`.
//! Items that belong to the whole system, and Windows scheduled tasks, are listed for
//! information only.

pub mod runner;
pub mod schtasks;
pub mod systemd;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::l10n::Lang;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StartupRequest {
    pub lang: Lang,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: the system folders to read (`/etc/xdg/autostart` on Linux,
    /// `/Library/LaunchAgents` and `/Library/LaunchDaemons` on a Mac).
    pub system_dirs: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartupKind {
    /// macOS: a launchd agent, started when the person logs in.
    LaunchAgent,
    /// macOS: a launchd daemon, started with the system.
    LaunchDaemon,
    /// Windows: a value in a `Run` registry key.
    RegistryRun,
    /// Windows: a shortcut in a Startup folder.
    StartupFolder,
    /// Linux: a `.desktop` file in an autostart folder.
    Autostart,
    /// Linux: a unit of the person's own systemd manager.
    SystemdUnit,
    /// Windows: a scheduled task that runs when someone signs in.
    ScheduledTask,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartupScope {
    /// Only for this person.
    User,
    /// For everyone on the computer.
    System,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    /// What to send back to change it.
    pub id: String,
    pub name: String,
    pub kind: StartupKind,
    pub scope: StartupScope,
    /// Where it is set: a file, or a registry key and value name.
    pub location: String,
    /// The program it starts, when it can be told.
    pub program: Option<String>,
    /// The program is a full path that no longer exists.
    pub program_missing: bool,
    /// macOS: the `.app` it belongs to, when found.
    pub app: Option<String>,
    /// Where to read its app's icon, as in a scan item.
    pub app_icon: Option<String>,
    pub enabled: bool,
    /// AllClean can turn it on or off.
    pub can_change: bool,
    /// Only an administrator can turn it on or off (Windows, for everyone's items).
    pub needs_admin: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupResult {
    pub items: Vec<StartupItem>,
    pub supported: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SetStartupRequest {
    /// An id from a [`StartupResult`].
    pub id: String,
    pub enabled: bool,
    pub lang: Lang,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: as in [`StartupRequest`].
    pub system_dirs: Option<Vec<String>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetStartupResult {
    pub changed: bool,
    /// The item as it is now.
    pub item: Option<StartupItem>,
    /// Nothing was changed because only an administrator may change this item.
    pub needs_admin: bool,
    pub error: Option<String>,
}

impl SetStartupResult {
    fn failed(message: impl Into<String>) -> SetStartupResult {
        SetStartupResult {
            error: Some(message.into()),
            ..SetStartupResult::default()
        }
    }
}

/// Lists what starts with the computer.
pub fn list_startup(request: &StartupRequest) -> StartupResult {
    platform::list(request)
}

/// Turns one item on or off. The id must be in a fresh listing.
pub fn set_startup(request: &SetStartupRequest) -> SetStartupResult {
    let listing = StartupRequest {
        lang: request.lang,
        home: request.home.clone(),
        system_dirs: request.system_dirs.clone(),
    };
    let Some(item) = list_startup(&listing)
        .items
        .into_iter()
        .find(|i| i.id == request.id)
    else {
        return SetStartupResult::failed("unknown item");
    };
    if item.needs_admin {
        return SetStartupResult {
            needs_admin: true,
            item: Some(item),
            ..SetStartupResult::default()
        };
    }
    if !item.can_change {
        return SetStartupResult::failed("this item can't be changed");
    }
    if item.enabled == request.enabled {
        return SetStartupResult {
            item: Some(item),
            ..SetStartupResult::default()
        };
    }
    match platform::set(request, &item) {
        Ok(()) => SetStartupResult {
            changed: true,
            item: list_startup(&listing)
                .items
                .into_iter()
                .find(|i| i.id == request.id),
            ..SetStartupResult::default()
        },
        Err(message) => SetStartupResult::failed(message),
    }
}

fn home_of(request_home: Option<&str>) -> PathBuf {
    request_home
        .map(PathBuf::from)
        .unwrap_or_else(crate::fsutil::home)
}

/// True for a full path that is not there. A bare name is looked up at start time, so it
/// is never called missing.
fn is_missing(program: Option<&str>) -> bool {
    program.is_some_and(|p| Path::new(p).is_absolute() && !crate::fsutil::exists(Path::new(p)))
}

/// Linux autostart entries (freedesktop.org Desktop Application Autostart).
pub mod xdg {
    use super::*;
    use crate::fsutil;

    const PREFIX: &str = "autostart:";

    /// One `.desktop` file, after the user's file has replaced a system one of the same name.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Entry {
        pub file_name: String,
        pub path: PathBuf,
        pub scope: StartupScope,
        pub name: String,
        pub program: Option<String>,
        pub icon: Option<String>,
        pub enabled: bool,
    }

    /// The keys of the `[Desktop Entry]` group, in order.
    pub fn desktop_keys(text: &str) -> Vec<(String, String)> {
        text.lines()
            .skip_while(|l| l.trim() != "[Desktop Entry]")
            .skip(1)
            .take_while(|l| !l.trim_start().starts_with('['))
            .filter_map(|l| l.split_once('='))
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            .collect()
    }

    fn parse(path: &Path, scope: StartupScope) -> Option<Entry> {
        let text = std::fs::read_to_string(path).ok()?;
        let keys = desktop_keys(&text);
        let get = |key: &str| keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let is_true = |key: &str| get(key).is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let is_false = |key: &str| get(key).is_some_and(|v| v.eq_ignore_ascii_case("false"));
        let file_name = fsutil::file_name(path);
        let stem = file_name.trim_end_matches(".desktop").to_string();
        Some(Entry {
            name: get("Name").unwrap_or(stem),
            program: get("Exec").and_then(|e| exec_program(&e)),
            icon: get("Icon"),
            enabled: !is_true("Hidden") && !is_false("X-GNOME-Autostart-enabled"),
            file_name,
            path: path.to_path_buf(),
            scope,
        })
    }

    /// The program of an `Exec` line, as the Desktop Entry spec reads it: string escapes
    /// first, then a quoted first argument keeps its spaces and loses its quotes.
    pub fn exec_program(exec: &str) -> Option<String> {
        let line = unescape_string(exec.trim());
        let Some(quoted) = line.strip_prefix('"') else {
            return line.split_whitespace().next().map(str::to_string);
        };
        let mut program = String::new();
        let mut chars = quoted.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return (!program.is_empty()).then_some(program),
                '\\' => program.extend(chars.next()),
                '%' if chars.as_str().starts_with('%') => {
                    chars.next();
                    program.push('%');
                }
                _ => program.push(c),
            }
        }
        // No closing quote: not a valid line, so no program can be told.
        None
    }

    /// The escapes of a desktop file string value: `\s`, `\n`, `\t`, `\r` and `\\`.
    fn unescape_string(value: &str) -> String {
        let mut out = String::new();
        let mut chars = value.chars();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match chars.next() {
                Some('s') => out.push(' '),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        }
        out
    }

    fn desktop_files(dir: &Path) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = fsutil::children(dir)
            .into_iter()
            .filter(|p| fsutil::extension(p) == "desktop" && p.is_file())
            .collect();
        files.sort();
        files
    }

    /// Entries from the user's folder and the system folders. A user file hides a system
    /// file of the same name, as the spec says.
    pub fn entries(user_dir: &Path, system_dirs: &[PathBuf]) -> Vec<Entry> {
        let mut list: Vec<Entry> = desktop_files(user_dir)
            .iter()
            .filter_map(|p| parse(p, StartupScope::User))
            .collect();
        for dir in system_dirs {
            for path in desktop_files(dir) {
                let name = fsutil::file_name(&path);
                if !list.iter().any(|e| e.file_name == name)
                    && let Some(entry) = parse(&path, StartupScope::System)
                {
                    list.push(entry);
                }
            }
        }
        list
    }

    pub fn to_item(entry: &Entry, icon: Option<String>) -> StartupItem {
        StartupItem {
            id: format!("{PREFIX}{}", entry.file_name),
            name: entry.name.clone(),
            kind: StartupKind::Autostart,
            scope: entry.scope,
            location: entry.path.to_string_lossy().into_owned(),
            program_missing: is_missing(entry.program.as_deref()),
            program: entry.program.clone(),
            app: None,
            app_icon: icon,
            enabled: entry.enabled,
            can_change: true,
            needs_admin: false,
        }
    }

    /// Sets `key=value` in the `[Desktop Entry]` group, adding the key at the group's end.
    pub fn with_key(text: &str, key: &str, value: &str) -> Option<String> {
        let lines: Vec<&str> = text.lines().collect();
        let start = lines.iter().position(|l| l.trim() == "[Desktop Entry]")?;
        let end = lines[start + 1..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(lines.len(), |i| start + 1 + i);
        let line = format!("{key}={value}");
        let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
        let existing = (start + 1..end).find(|&i| {
            lines[i]
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == key)
        });
        match existing {
            Some(i) => out[i] = line,
            None => {
                // Keep blank lines that close the group after the new key.
                let mut at = end;
                while at > start + 1 && lines[at - 1].trim().is_empty() {
                    at -= 1;
                }
                out.insert(at, line);
            }
        }
        Some(out.join("\n") + "\n")
    }

    /// The new text of the user's override for `entry`.
    fn override_text(entry: &Entry, user_file: &Path, enabled: bool) -> Result<String, String> {
        let source = if fsutil::exists(user_file) {
            user_file
        } else {
            &entry.path
        };
        let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
        let mut text = with_key(&text, "Hidden", if enabled { "false" } else { "true" })
            .ok_or("not a desktop entry")?;
        let gnome = desktop_keys(&text)
            .into_iter()
            .any(|(k, _)| k == "X-GNOME-Autostart-enabled");
        if enabled && gnome {
            text = with_key(&text, "X-GNOME-Autostart-enabled", "true")
                .ok_or("not a desktop entry")?;
        }
        Ok(text)
    }

    /// Writes the user's override for `entry`, copying the system file first when needed.
    /// Links are refused, never followed or replaced.
    pub fn set(user_dir: &Path, entry: &Entry, enabled: bool) -> Result<(), String> {
        if fsutil::exists(user_dir) && !fsutil::is_real_dir(user_dir) {
            return Err("the autostart folder is a link".into());
        }
        std::fs::create_dir_all(user_dir).map_err(|e| e.to_string())?;
        let user_file = user_dir.join(&entry.file_name);
        let is_link = std::fs::symlink_metadata(&user_file).is_ok_and(|m| !m.is_file());
        if is_link {
            return Err("the autostart file is a link".into());
        }
        let text = override_text(entry, &user_file, enabled)?;
        let temp = user_dir.join(format!(".{}.allclean-tmp", entry.file_name));
        std::fs::write(&temp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&temp, &user_file).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            e.to_string()
        })
    }

    /// The file name in an id from [`to_item`].
    pub fn file_name_of(id: &str) -> Option<&str> {
        id.strip_prefix(PREFIX)
    }
}

/// launchd on a Mac: what can be read without the system, and the commands that change it.
pub mod launchd {
    use std::collections::HashMap;
    use std::path::Path;

    use super::runner::Runner;

    pub const LAUNCHCTL: &str = "/bin/launchctl";

    /// Turns the person's agent on or off for the next sign-in, then loads or unloads it
    /// now, so turning one off also stops the program it runs. Only the first step must
    /// work: an agent that was not loaded, or already was, keeps its new state.
    pub fn set_agent(
        runner: &dyn Runner,
        uid: u32,
        label: &str,
        plist: &Path,
        enabled: bool,
    ) -> Result<(), String> {
        if !is_safe_label(label) {
            return Err("unexpected label".into());
        }
        let domain = format!("gui/{uid}");
        let service = format!("{domain}/{label}");
        if enabled {
            runner.run(LAUNCHCTL, &["enable", &service])?;
            if let Some(path) = plist.to_str() {
                let _ = runner.run(LAUNCHCTL, &["bootstrap", &domain, path]);
            }
        } else {
            runner.run(LAUNCHCTL, &["disable", &service])?;
            let _ = runner.run(LAUNCHCTL, &["bootout", &service]);
        }
        Ok(())
    }

    /// Labels may only hold these characters before they go into a launchctl argument.
    pub fn is_safe_label(label: &str) -> bool {
        !label.is_empty()
            && !label.starts_with('-')
            && label.len() <= 255
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    }

    /// Reads `launchctl print-disabled` output: label to "is disabled".
    pub fn parse_disabled(text: &str) -> HashMap<String, bool> {
        text.lines()
            .filter_map(|line| {
                let (label, state) = line.trim().split_once("=>")?;
                let label = label.trim().trim_matches('"').to_string();
                let state = state.trim();
                let disabled = match state {
                    "disabled" | "true" => true,
                    "enabled" | "false" => false,
                    _ => return None,
                };
                Some((label, disabled))
            })
            .collect()
    }

    /// The `.app` a program lives in: `/Applications/X.app/Contents/MacOS/x` -> `/Applications/X.app`.
    pub fn app_of(program: &str) -> Option<String> {
        let end = program.find(".app/").map(|i| i + 4)?;
        Some(program[..end].to_string())
    }
}

/// Windows Run keys and Startup folders: what can be read without the registry.
pub mod windows {
    use std::time::{SystemTime, UNIX_EPOCH};

    /// StartupApproved: an odd first byte means Task Manager turned it off.
    pub fn approved(value: Option<&[u8]>) -> bool {
        value.and_then(|v| v.first()).is_none_or(|b| b & 1 == 0)
    }

    /// The 12 bytes Task Manager writes: 2 for on; 3 and the time it was turned off for off.
    pub fn approval_value(enabled: bool, now: SystemTime) -> [u8; 12] {
        let mut value = [0u8; 12];
        if enabled {
            value[0] = 2;
            return value;
        }
        value[0] = 3;
        // FILETIME: 100 ns steps since 1601.
        const SECONDS_1601_TO_1970: u64 = 11_644_473_600;
        let since = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        let ticks = (since.as_secs() + SECONDS_1601_TO_1970) * 10_000_000
            + u64::from(since.subsec_nanos() / 100);
        value[4..].copy_from_slice(&ticks.to_le_bytes());
        value
    }

    /// Replaces `%NAME%` with the variable's value, as Windows does for REG_EXPAND_SZ.
    pub fn expand(text: &str, lookup: impl Fn(&str) -> Option<String>) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find('%') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find('%') {
                Some(end) if end > 0 => match lookup(&after[..end]) {
                    Some(value) => {
                        out.push_str(&value);
                        rest = &after[end + 1..];
                    }
                    None => {
                        out.push('%');
                        rest = after;
                    }
                },
                _ => {
                    out.push('%');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// The program in a command line: the quoted part, or up to `.exe`, or the first word.
    pub fn program(command: &str) -> Option<String> {
        let command = command.trim();
        if let Some(quoted) = command.strip_prefix('"') {
            return quoted.split('"').next().map(str::to_string);
        }
        let lower = command.to_lowercase();
        if let Some(i) = lower.find(".exe") {
            return Some(command[..i + 4].to_string());
        }
        command.split_whitespace().next().map(str::to_string)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::runner::SystemRunner;
    use super::*;
    use crate::apps::InstalledApps;
    use crate::model::RunningApps;

    fn dirs(request_home: Option<&str>, system: Option<&[String]>) -> (PathBuf, Vec<PathBuf>) {
        let home = home_of(request_home);
        let system = match system {
            Some(list) => list.iter().map(PathBuf::from).collect(),
            None => vec![PathBuf::from("/etc/xdg/autostart")],
        };
        (home.join(".config/autostart"), system)
    }

    pub fn list(request: &StartupRequest) -> StartupResult {
        let (user, system) = dirs(request.home.as_deref(), request.system_dirs.as_deref());
        let home = home_of(request.home.as_deref());
        let apps = InstalledApps::load(&RunningApps::default(), &home);
        let mut items: Vec<StartupItem> = xdg::entries(&user, &system)
            .iter()
            .map(|e| {
                let icon = e
                    .icon
                    .as_deref()
                    .and_then(|i| apps.icon_for(i))
                    .or_else(|| apps.icon_for(&e.name));
                xdg::to_item(e, icon)
            })
            .collect();
        // systemd's user manager belongs to the person running AllClean, never to another
        // home folder given for a test.
        if request.home.is_none()
            && let Some(systemctl) = systemd::systemctl()
        {
            let icon = |name: &str| apps.icon_for(name);
            items.extend(systemd::items(&SystemRunner, systemctl, &home, &icon));
        }
        StartupResult {
            items,
            supported: true,
        }
    }

    pub fn set(request: &SetStartupRequest, item: &StartupItem) -> Result<(), String> {
        if let Some(unit) = systemd::unit_of(&item.id) {
            let systemctl = systemd::systemctl().ok_or("systemctl was not found")?;
            return systemd::set(&SystemRunner, systemctl, unit, request.enabled);
        }
        let (user, system) = dirs(request.home.as_deref(), request.system_dirs.as_deref());
        let file_name = xdg::file_name_of(&item.id).ok_or("unknown item")?;
        let entry = xdg::entries(&user, &system)
            .into_iter()
            .find(|e| e.file_name == file_name)
            .ok_or("unknown item")?;
        xdg::set(&user, &entry, request.enabled)
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::collections::HashMap;

    use super::launchd::LAUNCHCTL;
    use super::runner::{Runner, SystemRunner};
    use super::*;
    use crate::apps::InstalledApps;
    use crate::fsutil;
    use crate::model::RunningApps;

    const PREFIX: &str = "launchd:";

    struct Place {
        dir: PathBuf,
        kind: StartupKind,
        scope: StartupScope,
    }

    fn places(home: &Path, system: Option<&[String]>) -> Vec<Place> {
        let mut list = vec![Place {
            dir: home.join("Library/LaunchAgents"),
            kind: StartupKind::LaunchAgent,
            scope: StartupScope::User,
        }];
        let system: Vec<PathBuf> = match system {
            Some(dirs) => dirs.iter().map(PathBuf::from).collect(),
            None => vec![
                PathBuf::from("/Library/LaunchAgents"),
                PathBuf::from("/Library/LaunchDaemons"),
            ],
        };
        for dir in system {
            let kind = if dir.ends_with("LaunchDaemons") {
                StartupKind::LaunchDaemon
            } else {
                StartupKind::LaunchAgent
            };
            list.push(Place {
                dir,
                kind,
                scope: StartupScope::System,
            });
        }
        list
    }

    fn uid() -> u32 {
        // SAFETY: getuid has no preconditions and cannot fail.
        unsafe { libc::getuid() }
    }

    fn overrides(domain: &str) -> HashMap<String, bool> {
        SystemRunner
            .run(LAUNCHCTL, &["print-disabled", domain])
            .map(|t| launchd::parse_disabled(&t))
            .unwrap_or_default()
    }

    struct Job {
        label: String,
        program: Option<String>,
        disabled: bool,
    }

    fn read_job(path: &Path) -> Option<Job> {
        let value = plist::Value::from_file(path).ok()?;
        let dict = value.as_dictionary()?;
        let label = dict.get("Label")?.as_string()?.to_string();
        let program = dict
            .get("Program")
            .and_then(|v| v.as_string())
            .or_else(|| {
                dict.get("ProgramArguments")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_string())
            })
            .map(str::to_string);
        let disabled = dict
            .get("Disabled")
            .and_then(|v| v.as_boolean())
            .unwrap_or(false);
        Some(Job {
            label,
            program,
            disabled,
        })
    }

    pub fn list(request: &StartupRequest) -> StartupResult {
        let home = home_of(request.home.as_deref());
        let apps = InstalledApps::load(&RunningApps::default(), &home);
        let user_overrides = overrides(&format!("gui/{}", uid()));
        let system_overrides = overrides("system");
        let mut items = Vec::new();
        for place in places(&home, request.system_dirs.as_deref()) {
            let overrides = match place.scope {
                StartupScope::User => &user_overrides,
                StartupScope::System => &system_overrides,
            };
            let mut files = fsutil::children(&place.dir);
            files.sort();
            for path in files
                .into_iter()
                .filter(|p| fsutil::extension(p) == "plist")
            {
                let Some(job) = read_job(&path) else {
                    continue;
                };
                let app = job
                    .program
                    .as_deref()
                    .and_then(launchd::app_of)
                    .or_else(|| apps.icon_for(&job.label));
                let user = place.scope == StartupScope::User;
                items.push(StartupItem {
                    id: format!("{PREFIX}{}", path.to_string_lossy()),
                    name: app
                        .as_deref()
                        .and_then(|a| Path::new(a).file_stem())
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| job.label.clone()),
                    kind: place.kind,
                    scope: place.scope,
                    location: path.to_string_lossy().into_owned(),
                    program_missing: is_missing(job.program.as_deref()),
                    program: job.program,
                    app_icon: app.clone(),
                    app,
                    enabled: !overrides.get(&job.label).copied().unwrap_or(job.disabled),
                    can_change: user && launchd::is_safe_label(&job.label),
                    needs_admin: false,
                });
            }
        }
        StartupResult {
            items,
            supported: true,
        }
    }

    pub fn set(request: &SetStartupRequest, item: &StartupItem) -> Result<(), String> {
        if item.scope != StartupScope::User {
            return Err("system items are read-only".into());
        }
        let path = Path::new(item.id.strip_prefix(PREFIX).ok_or("unknown item")?);
        let job = read_job(path).ok_or("unreadable item")?;
        launchd::set_agent(&SystemRunner, uid(), &job.label, path, request.enabled)
    }
}

#[cfg(windows)]
mod platform {
    use std::time::SystemTime;

    use super::runner::SystemRunner;
    use super::*;
    use crate::apps::InstalledApps;
    use crate::fsutil;
    use crate::model::RunningApps;
    use crate::winreg::{Key, Root, Value, View, set_binary};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
    const STARTUP_FOLDER: &str = r"Microsoft\Windows\Start Menu\Programs\Startup";

    /// One place things start from, and where Task Manager keeps their on/off state.
    struct Source {
        tag: &'static str,
        root: Root,
        view: View,
        approved: &'static str,
    }

    const RUN_SOURCES: [Source; 3] = [
        Source {
            tag: "run:hkcu:",
            root: Root::CurrentUser,
            view: View::Default,
            approved: "Run",
        },
        Source {
            tag: "run:hklm:",
            root: Root::LocalMachine,
            view: View::Bits64,
            approved: "Run",
        },
        Source {
            tag: "run32:hklm:",
            root: Root::LocalMachine,
            view: View::Bits32,
            approved: "Run32",
        },
    ];

    fn approved_bytes(root: Root, group: &str, name: &str) -> Option<Vec<u8>> {
        match Key::open(root, &format!(r"{APPROVED}\{group}"), View::Default)?.value(name)? {
            Value::Binary(bytes) => Some(bytes),
            _ => None,
        }
    }

    fn hive_name(root: Root) -> &'static str {
        match root {
            Root::CurrentUser => "HKEY_CURRENT_USER",
            Root::LocalMachine => "HKEY_LOCAL_MACHINE",
        }
    }

    /// What was read about one item, before it is described.
    struct Found {
        id: String,
        name: String,
        kind: StartupKind,
        root: Root,
        location: String,
        program: Option<String>,
        enabled: bool,
    }

    fn item(found: Found, apps: &InstalledApps) -> StartupItem {
        let user = found.root == Root::CurrentUser;
        let icon = apps.icon_for(&found.name).or_else(|| {
            found
                .program
                .as_deref()
                .and_then(|p| Path::new(p).file_stem())
                .and_then(|s| apps.icon_for(&s.to_string_lossy()))
        });
        StartupItem {
            id: found.id,
            name: found.name,
            kind: found.kind,
            scope: if user {
                StartupScope::User
            } else {
                StartupScope::System
            },
            location: found.location,
            program_missing: is_missing(found.program.as_deref()),
            program: found.program,
            app: None,
            app_icon: icon,
            enabled: found.enabled,
            can_change: user,
            needs_admin: !user,
        }
    }

    fn run_items(apps: &InstalledApps) -> Vec<StartupItem> {
        let mut items = Vec::new();
        for source in &RUN_SOURCES {
            let Some(key) = Key::open(source.root, RUN, source.view) else {
                continue;
            };
            for (name, value) in key.values() {
                let Value::Text(command) = value else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                let expanded = windows::expand(&command, |v| std::env::var(v).ok());
                let approved = approved_bytes(source.root, source.approved, &name);
                let found = Found {
                    id: format!("{}{name}", source.tag),
                    location: format!(r"{}\{RUN}\{name}", hive_name(source.root)),
                    name,
                    kind: StartupKind::RegistryRun,
                    root: source.root,
                    program: windows::program(&expanded),
                    enabled: windows::approved(approved.as_deref()),
                };
                items.push(item(found, apps));
            }
        }
        items
    }

    fn folder_items(home: &Path, apps: &InstalledApps) -> Vec<StartupItem> {
        let mut folders = vec![(
            "folder:user:",
            Root::CurrentUser,
            home.join("AppData/Roaming").join(STARTUP_FOLDER),
        )];
        if let Some(common) = std::env::var_os("ProgramData") {
            folders.push((
                "folder:common:",
                Root::LocalMachine,
                PathBuf::from(common).join(STARTUP_FOLDER),
            ));
        }
        let mut items = Vec::new();
        for (tag, root, dir) in folders {
            let mut files = fsutil::children(&dir);
            files.sort();
            for path in files {
                let file = fsutil::file_name(&path);
                if file.eq_ignore_ascii_case("desktop.ini") || !path.is_file() {
                    continue;
                }
                let approved = approved_bytes(root, "StartupFolder", &file);
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| file.clone());
                let is_shortcut = fsutil::extension(&path) == "lnk";
                let found = Found {
                    id: format!("{tag}{file}"),
                    name: stem,
                    kind: StartupKind::StartupFolder,
                    root,
                    location: path.to_string_lossy().into_owned(),
                    program: (!is_shortcut).then(|| path.to_string_lossy().into_owned()),
                    enabled: windows::approved(approved.as_deref()),
                };
                items.push(item(found, apps));
            }
        }
        items
    }

    /// Scheduled tasks that run at sign-in, from Windows' own schtasks program.
    fn task_items(apps: &InstalledApps) -> Vec<StartupItem> {
        let env = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let schtasks = crate::catalog::windows_folder(env("SystemRoot"), env("windir"))
            .join(r"System32\schtasks.exe");
        let Some(schtasks) = schtasks.to_str() else {
            return Vec::new();
        };
        let me = std::env::var("USERNAME").unwrap_or_default();
        let icon = |name: &str| apps.icon_for(name);
        schtasks::items(&SystemRunner, schtasks, &me, &icon)
    }

    pub fn list(request: &StartupRequest) -> StartupResult {
        let home = home_of(request.home.as_deref());
        let apps = InstalledApps::load(&RunningApps::default(), &home);
        let mut items = run_items(&apps);
        items.extend(folder_items(&home, &apps));
        // Tasks belong to this computer, never to another home folder given for a test.
        if request.home.is_none() {
            items.extend(task_items(&apps));
        }
        StartupResult {
            items,
            supported: true,
        }
    }

    pub fn set(request: &SetStartupRequest, item: &StartupItem) -> Result<(), String> {
        let (group, name) = if let Some(name) = item.id.strip_prefix("run:hkcu:") {
            ("Run", name)
        } else if let Some(name) = item.id.strip_prefix("folder:user:") {
            ("StartupFolder", name)
        } else {
            return Err("only an administrator can change this item".into());
        };
        let value = windows::approval_value(request.enabled, SystemTime::now());
        set_binary(&format!(r"{APPROVED}\{group}"), name, &value)
            .map_err(|code| format!("the registry refused the change (error {code})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn task_manager_values() {
        assert!(windows::approved(None));
        assert!(windows::approved(Some(&[2, 0, 0, 0])));
        assert!(windows::approved(Some(&[6, 0])));
        assert!(!windows::approved(Some(&[3, 0, 0, 0, 1, 2])));
        assert!(!windows::approved(Some(&[7])));
        assert_eq!(
            windows::approval_value(true, UNIX_EPOCH),
            [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        );
        let off = windows::approval_value(false, UNIX_EPOCH + Duration::from_secs(1));
        assert_eq!(off[0], 3);
        let ticks = u64::from_le_bytes(off[4..].try_into().unwrap());
        assert_eq!(ticks, (11_644_473_600 + 1) * 10_000_000);
    }

    #[test]
    fn windows_command_lines() {
        let env = |name: &str| (name == "ProgramFiles").then(|| r"C:\Program Files".to_string());
        assert_eq!(
            windows::expand(r"%ProgramFiles%\App\app.exe --min %UNKNOWN% 100%", env),
            r"C:\Program Files\App\app.exe --min %UNKNOWN% 100%"
        );
        assert_eq!(
            windows::program(r#""C:\Program Files\App\app.exe" --tray"#).as_deref(),
            Some(r"C:\Program Files\App\app.exe")
        );
        assert_eq!(
            windows::program(r"C:\Program Files\Tool\tool.EXE -silent").as_deref(),
            Some(r"C:\Program Files\Tool\tool.EXE")
        );
        assert_eq!(
            windows::program("rundll32 x.dll").as_deref(),
            Some("rundll32")
        );
    }

    #[test]
    fn launchctl_output_and_labels() {
        let text = "disabled services = {\n\t\"com.example.agent\" => disabled\n\t\"com.other\" => enabled\n\t\"com.old\" => true\n}\n";
        let map = launchd::parse_disabled(text);
        assert_eq!(map.get("com.example.agent"), Some(&true));
        assert_eq!(map.get("com.other"), Some(&false));
        assert_eq!(map.get("com.old"), Some(&true));
        assert!(launchd::is_safe_label("com.example.agent-2_x"));
        assert!(!launchd::is_safe_label("-x"));
        assert!(!launchd::is_safe_label("a b"));
        assert!(!launchd::is_safe_label("a/../b"));
        assert_eq!(
            launchd::app_of("/Applications/Zoom.app/Contents/MacOS/zoom").as_deref(),
            Some("/Applications/Zoom.app")
        );
    }

    #[test]
    fn turning_an_agent_off_also_stops_it_and_on_also_loads_it() {
        use super::runner::fake::FakeRunner;
        let plist = Path::new("/Users/ana/Library/LaunchAgents/com.example.agent.plist");
        let runner = FakeRunner::default()
            .answer("/bin/launchctl disable", Ok(""))
            .answer("/bin/launchctl enable", Ok(""))
            .answer(
                "/bin/launchctl bootout",
                Err("Boot-out failed: 3: No such process"),
            )
            .answer("/bin/launchctl bootstrap", Ok(""));
        launchd::set_agent(&runner, 501, "com.example.agent", plist, false).unwrap();
        launchd::set_agent(&runner, 501, "com.example.agent", plist, true).unwrap();
        assert_eq!(
            *runner.calls.borrow(),
            [
                "/bin/launchctl disable gui/501/com.example.agent",
                "/bin/launchctl bootout gui/501/com.example.agent",
                "/bin/launchctl enable gui/501/com.example.agent",
                "/bin/launchctl bootstrap gui/501 /Users/ana/Library/LaunchAgents/com.example.agent.plist",
            ]
        );

        // When launchd refuses the change itself, the agent is left running as it was.
        let refusing = FakeRunner::default().answer("/bin/launchctl disable", Err("denied"));
        assert!(launchd::set_agent(&refusing, 501, "com.example.agent", plist, false).is_err());
        assert_eq!(refusing.calls.borrow().len(), 1);
        assert!(launchd::set_agent(&refusing, 501, "-x", plist, false).is_err());
    }

    #[test]
    fn exec_programs_lose_their_quotes() {
        assert_eq!(
            xdg::exec_program(r#""/opt/All Clean/AllClean.AppImage" --background"#).as_deref(),
            Some("/opt/All Clean/AllClean.AppImage")
        );
        assert_eq!(
            xdg::exec_program("/usr/bin/tool --min").as_deref(),
            Some("/usr/bin/tool")
        );
        // As AllClean writes them: `$`, `\` and `%` escaped inside the quotes.
        assert_eq!(
            xdg::exec_program(r#""/a\\$b/c\\\\d/100%%" --background"#).as_deref(),
            Some(r"/a$b/c\d/100%")
        );
        assert_eq!(xdg::exec_program(r#""/no/end"#), None);
        assert_eq!(xdg::exec_program("   "), None);
    }

    #[test]
    fn desktop_keys_are_set_inside_their_group() {
        let text = "[Desktop Entry]\nName=Tool\nExec=tool\n\n[Desktop Action x]\nName=Other\n";
        let hidden = xdg::with_key(text, "Hidden", "true").unwrap();
        assert_eq!(
            hidden,
            "[Desktop Entry]\nName=Tool\nExec=tool\nHidden=true\n\n[Desktop Action x]\nName=Other\n"
        );
        let shown = xdg::with_key(&hidden, "Hidden", "false").unwrap();
        assert!(shown.contains("Hidden=false\n") && !shown.contains("Hidden=true"));
        assert!(xdg::with_key("Name=x\n", "Hidden", "true").is_none());
    }
}
