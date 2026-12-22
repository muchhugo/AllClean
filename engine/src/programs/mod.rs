//! Programs installed on Windows and Linux: listing them, removing one the way it was
//! installed, and finding what it leaves behind, as Revo Uninstaller does. (The Mac has its
//! own uninstaller in [`crate::uninstaller`].)
//!
//! Removing always goes through the program's own way out: its uninstaller on Windows,
//! `flatpak uninstall` or `snap remove` on Linux. Distro packages are never removed from
//! here, since that needs the package manager as root: the exact command is shown instead.
//! Only an AppImage, which is one file, is removed by AllClean itself, like any cleaned
//! item. Leftovers are offered afterwards, and every one of them still goes through the
//! guard of [`crate::move_to_trash`] when the person chooses it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::model::Rule;

// The logic of every system is built and tested on all of them; each uses its own part.
#[cfg_attr(not(windows), allow(dead_code))]
mod command;
#[allow(dead_code)]
mod leftovers;
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
mod linux;
#[cfg_attr(not(windows), allow(dead_code))]
mod registry;
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
mod run;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramKind {
    /// Windows: a program in the registry's Uninstall keys.
    Windows,
    Flatpak,
    Snap,
    /// Linux: one file, usually with a launcher next to it.
    AppImage,
    /// Linux: installed by the distro's package manager.
    Package,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProgramScope {
    /// Only for this person.
    User,
    /// For everyone on the computer. Removing it asks for an administrator's password.
    System,
}

/// How a program goes away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Removal {
    /// AllClean starts the program's own uninstaller (or `flatpak`, `snap`) and waits for it.
    Uninstaller,
    /// Its files go like any cleaned item, to the Trash or for good (AppImage).
    Files,
    /// Only from a terminal, as an administrator: the exact command is given.
    Terminal,
    /// Windows: its uninstall command can't be started safely from here, so Windows'
    /// own Settings page removes it.
    Settings,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    /// What to send back to remove it. Checked against a fresh listing each time.
    pub id: String,
    pub name: String,
    pub publisher: Option<String>,
    pub version: Option<String>,
    /// Bytes, as the installer or the disk says. 0 when not known.
    pub size: u64,
    /// Where to read its picture, as in a scan item.
    pub icon: Option<String>,
    pub kind: ProgramKind,
    pub scope: ProgramScope,
    /// The folder it is installed in, or the AppImage file.
    pub location: Option<String>,
    /// Linux: the launcher (`.desktop` file) it was found by.
    pub launcher: Option<String>,
    /// Linux: the Flatpak app id or the Snap name.
    pub package_id: Option<String>,
    pub removal: Removal,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProgramsRequest {
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests (Linux): a different root of the file tree.
    pub root: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramsResult {
    pub programs: Vec<Program>,
    /// False on systems where this uninstaller is not available (macOS has its own).
    pub supported: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UninstallRequest {
    /// An id from a [`ProgramsResult`].
    pub id: String,
    /// For an AppImage: delete its file for good instead of moving it to the Trash.
    pub permanent: bool,
    /// The "never delete" list, for the files of an AppImage.
    pub rules: Vec<Rule>,
    /// Only for tests: as in [`ProgramsRequest`].
    pub home: Option<String>,
    pub root: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UninstallOutcome {
    /// The uninstaller ran and ended, or the files went. Check `still_installed`.
    Finished,
    /// The person said no to the administrator prompt.
    Cancelled,
    /// It could not be started, or it ended with an error. `command`, when given, does
    /// the same from a terminal.
    Failed,
    /// It has to be removed from a terminal, with `command`.
    Terminal,
    /// Windows' Settings page has to remove it.
    Settings,
    /// The id is not in a fresh listing: it may already be gone.
    #[default]
    NotFound,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub outcome: UninstallOutcome,
    /// The program is still listed afterwards. Some uninstallers start a second program
    /// and end before it is done; the person finishes there and looks for leftovers then.
    pub still_installed: bool,
    /// The exact command to type in a terminal, when it must be removed that way.
    pub command: Option<String>,
    /// The uninstaller's exit code, when it gave one.
    pub exit_code: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftoverPlace {
    /// The folder the program was installed in.
    InstallFolder,
    /// `~/.config` on Linux.
    Settings,
    /// `%APPDATA%`, `%LOCALAPPDATA%`, `%PROGRAMDATA%`, `~/.local/share`, `~/.var/app`, `~/snap`.
    Data,
    /// `~/.cache` on Linux.
    Cache,
    /// A shortcut in the Start menu.
    Shortcut,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgramLeftover {
    pub path: String,
    pub size: u64,
    pub place: LeftoverPlace,
    /// Tied to the program for sure (its install folder, its Flatpak id). Found only by its
    /// name otherwise: worth a look before it goes, so it starts unticked.
    pub sure: bool,
    /// AllClean may remove it. Places for every user (Program Files, ProgramData) need an
    /// administrator: they are shown so the person knows, never removed from here.
    pub removable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LeftoversRequest {
    /// The program as it was listed before it was removed.
    pub program: Option<Program>,
    /// The "never delete" list: protected places are left out.
    pub rules: Vec<Rule>,
    /// Only for tests: as in [`ProgramsRequest`].
    pub home: Option<String>,
    pub root: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoversResult {
    /// The program is still installed: nothing is offered until it is gone.
    pub still_installed: bool,
    pub leftovers: Vec<ProgramLeftover>,
}

/// Lists the programs that can be removed from here.
pub fn list_programs(request: &ProgramsRequest) -> ProgramsResult {
    platform::list(request)
}

/// Removes one program the way it was installed, and waits for that to end. The id must
/// be in a fresh listing. Never runs a package manager as root.
pub fn uninstall_program(request: &UninstallRequest) -> UninstallResult {
    platform::uninstall(request)
}

/// What a removed program left behind. Nothing is offered while it is still installed.
pub fn program_leftovers(request: &LeftoversRequest) -> LeftoversResult {
    let Some(program) = request.program.as_ref() else {
        return LeftoversResult::default();
    };
    platform::leftovers(request, program)
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn home_of(request_home: Option<&str>) -> PathBuf {
    request_home
        .map(PathBuf::from)
        .unwrap_or_else(crate::fsutil::home)
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
/// True when `program` is still in `listing`: by its id, or by its name and maker (an
/// installer may register again under a new key).
fn still_listed(program: &Program, listing: &[Program]) -> bool {
    listing.iter().any(|p| {
        p.id == program.id
            || (p.kind == program.kind
                && p.name.eq_ignore_ascii_case(&program.name)
                && p.publisher == program.publisher)
    })
}

#[cfg(windows)]
mod platform {
    use super::*;

    pub fn list(_request: &ProgramsRequest) -> ProgramsResult {
        ProgramsResult {
            programs: registry::programs(&registry::SystemKeys, &env),
            supported: true,
        }
    }

    pub fn uninstall(request: &UninstallRequest) -> UninstallResult {
        let keys = registry::SystemKeys;
        let Some(found) = registry::find(&keys, &request.id, &env) else {
            return UninstallResult::default();
        };
        let mut result = match found.launch {
            Some(launch) => run::windows(&launch, &env),
            None => UninstallResult {
                outcome: UninstallOutcome::Settings,
                ..UninstallResult::default()
            },
        };
        result.still_installed = still_listed(&found.program, &registry::programs(&keys, &env));
        result
    }

    pub fn leftovers(request: &LeftoversRequest, program: &Program) -> LeftoversResult {
        let keys = registry::SystemKeys;
        let listing = registry::programs(&keys, &env);
        if still_listed(program, &listing) {
            return LeftoversResult {
                still_installed: true,
                ..LeftoversResult::default()
            };
        }
        let home = home_of(request.home.as_deref());
        let known = registry::known_apps(&keys, &env);
        let program_data = env("ProgramData").map(PathBuf::from);
        let found = leftovers::windows(
            program,
            &leftovers::WindowsPlaces {
                home: &home,
                program_data: program_data.as_deref(),
            },
            &known,
            &listing,
        );
        LeftoversResult {
            still_installed: false,
            leftovers: leftovers::measured(found, &request.rules, &home),
        }
    }

    fn env(name: &str) -> Option<String> {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::*;
    use crate::apps::InstalledApps;
    use crate::model::RunningApps;

    fn roots(home: Option<&str>, root: Option<&str>) -> linux::Roots {
        linux::Roots {
            home: home_of(home),
            root: root.map_or_else(|| PathBuf::from("/"), PathBuf::from),
        }
    }

    pub fn list(request: &ProgramsRequest) -> ProgramsResult {
        let roots = roots(request.home.as_deref(), request.root.as_deref());
        let apps = InstalledApps::load(&RunningApps::default(), &roots.home);
        ProgramsResult {
            programs: linux::programs(&roots, &|key| apps.icon_for(key)),
            supported: true,
        }
    }

    pub fn uninstall(request: &UninstallRequest) -> UninstallResult {
        let roots = roots(request.home.as_deref(), request.root.as_deref());
        linux::uninstall(&roots, request, &run::SystemRunner)
    }

    pub fn leftovers(request: &LeftoversRequest, program: &Program) -> LeftoversResult {
        let roots = roots(request.home.as_deref(), request.root.as_deref());
        if still_listed(program, &linux::programs(&roots, &|_| None)) {
            return LeftoversResult {
                still_installed: true,
                ..LeftoversResult::default()
            };
        }
        let installed = InstalledApps::load(&RunningApps::default(), &roots.home);
        let known = crate::orphans::linux_known_apps(&roots.home, &roots.root, &installed);
        let found = leftovers::linux(program, &roots, &known);
        LeftoversResult {
            still_installed: false,
            leftovers: leftovers::measured(found, &request.rules, &roots.home),
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    pub fn list(_request: &ProgramsRequest) -> ProgramsResult {
        ProgramsResult::default()
    }

    pub fn uninstall(_request: &UninstallRequest) -> UninstallResult {
        UninstallResult::default()
    }

    pub fn leftovers(_request: &LeftoversRequest, _program: &Program) -> LeftoversResult {
        LeftoversResult::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_system_can_be_listed() {
        let result = list_programs(&ProgramsRequest::default());
        assert_eq!(result.supported, !cfg!(target_os = "macos"));
        // Nothing is offered for a program that was never listed.
        assert!(
            program_leftovers(&LeftoversRequest::default())
                .leftovers
                .is_empty()
        );
    }
}
