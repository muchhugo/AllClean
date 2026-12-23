//! Linux: units of the person's own systemd manager (`systemctl --user`) that start when
//! they sign in.
//!
//! Units the person installed under their home folder can be turned on and off with
//! `systemctl --user enable` and `disable`, which only add or remove links; the unit file
//! itself is never touched. Units that came with the system (sound, keyring, desktop
//! services) are listed for information only.

use std::path::{Path, PathBuf};

use super::runner::Runner;
use super::{StartupItem, StartupKind, StartupScope, is_missing};

const PREFIX: &str = "systemd:";
/// Kinds of unit that can start by themselves at sign-in.
const KINDS: &[&str] = &[".service", ".timer", ".socket", ".path"];
/// Where systemctl is, so no folder in PATH decides which program runs.
const SYSTEMCTL: &[&str] = &["/usr/bin/systemctl", "/bin/systemctl"];

pub fn systemctl() -> Option<&'static str> {
    SYSTEMCTL.iter().copied().find(|p| Path::new(p).is_file())
}

/// A unit name that is safe to pass to systemctl: never an option, never a path, never a
/// template (which needs an instance to start), and of a kind that starts at sign-in.
pub fn is_safe_unit(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name.len() <= 255
        && !name.contains("@.")
        && KINDS
            .iter()
            .any(|k| name.ends_with(k) && name.len() > k.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.' | '@' | '\\'))
}

/// Reads `systemctl list-unit-files --no-legend` lines: unit name and its state.
pub fn parse_unit_files(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some((fields.next()?.to_string(), fields.next()?.to_string()))
        })
        .collect()
}

/// What `systemctl show` says about one unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unit {
    pub id: String,
    pub description: String,
    pub fragment: Option<PathBuf>,
    pub program: Option<String>,
}

/// Reads `systemctl show` output: one block of `Key=Value` lines per unit.
pub fn parse_show(text: &str) -> Vec<Unit> {
    text.split("\n\n")
        .filter_map(|block| {
            let mut unit = Unit::default();
            for line in block.lines() {
                let Some((key, value)) = line.split_once('=') else {
                    continue;
                };
                match key {
                    "Id" => unit.id = value.to_string(),
                    "Description" => unit.description = value.to_string(),
                    "FragmentPath" if !value.is_empty() => {
                        unit.fragment = Some(PathBuf::from(value));
                    }
                    "ExecStart" => unit.program = exec_path(value),
                    _ => {}
                }
            }
            (!unit.id.is_empty()).then_some(unit)
        })
        .collect()
}

/// The program in an `ExecStart` value: `{ path=/usr/bin/x ; argv[]=/usr/bin/x -y ; ... }`.
fn exec_path(value: &str) -> Option<String> {
    let start = value.find("path=")? + "path=".len();
    let rest = &value[start..];
    let end = rest.find(" ;").unwrap_or(rest.len());
    let path = rest[..end].trim();
    (!path.is_empty()).then(|| path.to_string())
}

/// The person's own units are the ones whose file is in their home folder.
fn scope_of(unit: &Unit, home: &Path) -> StartupScope {
    match &unit.fragment {
        Some(path) if path.starts_with(home) => StartupScope::User,
        _ => StartupScope::System,
    }
}

fn to_item(unit: &Unit, enabled: bool, scope: StartupScope, icon: Option<String>) -> StartupItem {
    let user = scope == StartupScope::User;
    StartupItem {
        id: format!("{PREFIX}{}", unit.id),
        name: if unit.description.trim().is_empty() {
            unit.id.clone()
        } else {
            unit.description.clone()
        },
        kind: StartupKind::SystemdUnit,
        scope,
        location: unit
            .fragment
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| unit.id.clone()),
        program_missing: is_missing(unit.program.as_deref()),
        program: unit.program.clone(),
        app: None,
        app_icon: icon,
        enabled,
        can_change: user,
        needs_admin: false,
    }
}

/// The units that start at sign-in, and the person's own units that were turned off (so
/// they can be turned on again). `icon` finds an app's icon by a name.
pub fn items(
    runner: &dyn Runner,
    systemctl: &str,
    home: &Path,
    icon: &dyn Fn(&str) -> Option<String>,
) -> Vec<StartupItem> {
    let Ok(listed) = runner.run(
        systemctl,
        &[
            "--user",
            "list-unit-files",
            "--no-legend",
            "--no-pager",
            "--state=enabled,disabled",
        ],
    ) else {
        return Vec::new();
    };
    let states: Vec<(String, String)> = parse_unit_files(&listed)
        .into_iter()
        .filter(|(name, _)| is_safe_unit(name))
        .collect();
    if states.is_empty() {
        return Vec::new();
    }
    let mut args = vec![
        "--user",
        "show",
        "--no-pager",
        "--property=Id,Description,FragmentPath,ExecStart",
        "--",
    ];
    args.extend(states.iter().map(|(name, _)| name.as_str()));
    let Ok(shown) = runner.run(systemctl, &args) else {
        return Vec::new();
    };
    parse_show(&shown)
        .iter()
        .filter_map(|unit| {
            let (_, state) = states.iter().find(|(name, _)| *name == unit.id)?;
            let enabled = state == "enabled";
            let scope = scope_of(unit, home);
            // A system unit that is off is not something that starts: leave it out.
            if !enabled && scope == StartupScope::System {
                return None;
            }
            let stem = unit
                .id
                .rsplit_once('.')
                .map_or(unit.id.as_str(), |(s, _)| s);
            Some(to_item(unit, enabled, scope, icon(stem)))
        })
        .collect()
}

/// The unit name in an id from [`items`].
pub fn unit_of(id: &str) -> Option<&str> {
    id.strip_prefix(PREFIX)
}

/// Turns a unit on or off for the next sign-in, then starts or stops it now. Only the first
/// step must work: a unit that can't start or stop right away still keeps its new state.
pub fn set(runner: &dyn Runner, systemctl: &str, unit: &str, enabled: bool) -> Result<(), String> {
    if !is_safe_unit(unit) {
        return Err("unexpected unit name".into());
    }
    let (change, now) = if enabled {
        ("enable", "start")
    } else {
        ("disable", "stop")
    };
    runner.run(systemctl, &["--user", change, "--", unit])?;
    let _ = runner.run(systemctl, &["--user", now, "--", unit]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    const LISTED: &str = "pipewire.service enabled enabled\nsyncthing.service enabled enabled\nbackup.timer disabled enabled\nold.service disabled enabled\nworker@.service enabled enabled\n-x.service enabled enabled\n";

    const SHOWN: &str = "Id=pipewire.service\nDescription=PipeWire Multimedia Service\nFragmentPath=/usr/lib/systemd/user/pipewire.service\nExecStart={ path=/usr/bin/pipewire ; argv[]=/usr/bin/pipewire ; ignore_errors=no ; start_time=[n/a] ; stop_time=[n/a] ; pid=0 ; code=(null) ; status=0/0 }\n\nId=syncthing.service\nDescription=Syncthing\nFragmentPath=/home/ana/.config/systemd/user/syncthing.service\nExecStart={ path=/home/ana/bin/syncthing ; argv[]=/home/ana/bin/syncthing serve ; ignore_errors=no }\n\nId=backup.timer\nDescription=\nFragmentPath=/home/ana/.config/systemd/user/backup.timer\nExecStart=\n\nId=old.service\nDescription=Old\nFragmentPath=/usr/lib/systemd/user/old.service\nExecStart=\n";

    fn runner() -> FakeRunner {
        FakeRunner::default()
            .answer("systemctl --user list-unit-files", Ok(LISTED))
            .answer("systemctl --user show", Ok(SHOWN))
            .answer("systemctl --user enable", Ok(""))
            .answer("systemctl --user disable", Ok(""))
            .answer("systemctl --user stop", Err("not running"))
    }

    #[test]
    fn lists_units_that_start_at_sign_in() {
        let runner = runner();
        let icon = |name: &str| (name == "syncthing").then(|| "/icons/syncthing.png".to_string());
        let items = items(&runner, "systemctl", Path::new("/home/ana"), &icon);
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "systemd:pipewire.service",
                "systemd:syncthing.service",
                "systemd:backup.timer"
            ],
            "a system unit that is off is left out"
        );
        let pipewire = &items[0];
        assert_eq!(pipewire.scope, StartupScope::System);
        assert!(!pipewire.can_change && pipewire.enabled);
        assert_eq!(pipewire.program.as_deref(), Some("/usr/bin/pipewire"));
        let sync = &items[1];
        assert_eq!(sync.scope, StartupScope::User);
        assert!(sync.can_change && sync.enabled);
        assert_eq!(sync.name, "Syncthing");
        assert_eq!(sync.kind, StartupKind::SystemdUnit);
        assert_eq!(sync.app_icon.as_deref(), Some("/icons/syncthing.png"));
        let backup = &items[2];
        assert!(backup.can_change && !backup.enabled);
        assert_eq!(backup.name, "backup.timer");
        assert_eq!(backup.program, None);
        // Templates and names that look like options never reach `systemctl show`.
        let calls = runner.calls.borrow();
        assert!(!calls[1].contains("worker@.service") && !calls[1].contains("-x.service"));
        assert!(calls[1].contains("-- pipewire.service"));
    }

    #[test]
    fn no_systemd_means_no_items() {
        let runner = FakeRunner::default();
        assert!(items(&runner, "systemctl", Path::new("/home/ana"), &|_| None).is_empty());
    }

    #[test]
    fn turning_off_also_stops_and_turning_on_also_starts() {
        let runner = runner();
        set(&runner, "systemctl", "syncthing.service", false).unwrap();
        assert_eq!(
            *runner.calls.borrow(),
            [
                "systemctl --user disable -- syncthing.service",
                "systemctl --user stop -- syncthing.service"
            ],
            "a unit that won't stop keeps its new state"
        );
        let runner = runner_without_enable();
        assert!(set(&runner, "systemctl", "syncthing.service", true).is_err());
        assert_eq!(
            runner.calls.borrow().len(),
            1,
            "no start when enable failed"
        );
        assert!(set(&runner, "systemctl", "--now", false).is_err());
    }

    fn runner_without_enable() -> FakeRunner {
        FakeRunner::default().answer("systemctl --user enable", Err("denied"))
    }

    #[test]
    fn unit_names() {
        assert!(is_safe_unit("syncthing.service"));
        assert!(is_safe_unit("app-org.gnome.Foo@autostart.service"));
        assert!(is_safe_unit("backup.timer"));
        assert!(!is_safe_unit("worker@.service"));
        assert!(!is_safe_unit("default.target"));
        assert!(!is_safe_unit(".service"));
        assert!(!is_safe_unit("--now.service"));
        assert!(!is_safe_unit("a/b.service"));
        assert!(!is_safe_unit("a b.service"));
    }
}
