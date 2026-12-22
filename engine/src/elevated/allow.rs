//! The only places the administrator helper may clean, and the check every path sent to
//! it goes through. The list is written here, in the program, never read from the request:
//! a request can only name one of these places, and anything else is refused.

use std::fmt;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::catalog;
use crate::sweep::Sweep;

/// Longest path text the helper reads. The places it knows are far shorter.
const MAX_PATH_LEN: usize = 1024;

/// How a place is cleaned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Entries inside go as the sweep allows; the folder itself stays.
    Sweep(Sweep),
    /// The place is one file, and it goes.
    File,
    /// The system's own tool cleans it. When the tool isn't installed, or the person
    /// protected something inside, the sweep runs instead, if there is one.
    Tool {
        name: &'static str,
        args: &'static [&'static str],
        fallback: Option<Sweep>,
    },
    /// The Windows Update download cache: swept only while the update service is stopped.
    WindowsUpdate(Sweep),
}

/// One place the helper may clean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub action: Action,
}

/// Why a path sent to the helper was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    TooLong,
    Nul,
    Relative,
    /// It has `.` or `..` in it.
    DotSteps,
    /// Not one of the places on the list.
    NotAllowed,
    /// The place, or a folder above it, is a link (a junction on Windows).
    Link,
    /// Not there, or not the kind of thing the list expects (a folder or a file).
    Missing,
    Unreadable,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// The places the helper may clean.
#[derive(Clone, Debug, Default)]
pub struct AllowList {
    places: Vec<Place>,
}

impl AllowList {
    /// A list of exactly these places. Places that are relative, or the top of a disk, are
    /// dropped, so a bad entry can never open up a whole disk.
    pub fn new(places: Vec<Place>) -> AllowList {
        let places = places
            .into_iter()
            .filter(|p| p.path.is_absolute() && p.path.parent().and_then(Path::parent).is_some())
            .collect();
        AllowList { places }
    }

    /// The places of this computer: on Linux, fixed folders under `/var`; on Windows,
    /// folders inside the real Windows folder, as the system reports it. None on a Mac.
    pub fn for_this_system() -> AllowList {
        if cfg!(target_os = "linux") {
            AllowList::new(linux_places())
        } else if cfg!(windows) {
            windows_folder().map_or_else(AllowList::default, |w| AllowList::new(windows_places(&w)))
        } else {
            AllowList::default()
        }
    }

    pub fn places(&self) -> &[Place] {
        &self.places
    }

    /// True when `raw` names one of the places, by its text alone. Cheap: nothing on disk
    /// is read, so the interface can call it while drawing. [`AllowList::check`] still
    /// decides before anything is cleaned.
    pub fn names_a_place(&self, raw: &str) -> bool {
        check_text(raw).is_ok() && self.find(raw).is_some()
    }

    /// The place `raw` names, after checking the text and the disk: the path is absolute,
    /// has no `.` or `..`, is exactly one of the places, and neither the place nor any
    /// folder above it is a link. The request is never trusted, so this runs again in the
    /// helper, as administrator, for every path it gets.
    pub fn check(&self, raw: &str) -> Result<&Place, Refusal> {
        check_text(raw)?;
        let place = self.find(raw).ok_or(Refusal::NotAllowed)?;
        check_on_disk(place)?;
        Ok(place)
    }

    fn find(&self, raw: &str) -> Option<&Place> {
        let wanted = Path::new(raw);
        self.places.iter().find(|p| same_path(&p.path, wanted))
    }
}

fn check_text(raw: &str) -> Result<(), Refusal> {
    if raw.is_empty() {
        return Err(Refusal::Empty);
    }
    if raw.len() > MAX_PATH_LEN {
        return Err(Refusal::TooLong);
    }
    if raw.contains('\0') {
        return Err(Refusal::Nul);
    }
    if raw
        .split(|c| c == '/' || (cfg!(windows) && c == '\\'))
        .any(|step| step == "." || step == "..")
    {
        return Err(Refusal::DotSteps);
    }
    if !Path::new(raw).is_absolute() {
        return Err(Refusal::Relative);
    }
    Ok(())
}

/// On Windows names don't tell case apart, and both slashes work; elsewhere the parts
/// must match exactly.
fn same_path(place: &Path, wanted: &Path) -> bool {
    if cfg!(windows) {
        let fold = |p: &Path| {
            p.to_string_lossy()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_lowercase()
        };
        fold(place) == fold(wanted)
    } else {
        place.components().eq(wanted.components())
    }
}

/// Neither the place nor a folder above it may be a link, so what is cleaned is really
/// where the list says. The place must be a real folder, or a file where the list says so.
fn check_on_disk(place: &Place) -> Result<(), Refusal> {
    for step in place.path.ancestors() {
        if is_top(step) {
            break;
        }
        let meta = match std::fs::symlink_metadata(step) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(Refusal::Missing),
            Err(_) => return Err(Refusal::Unreadable),
        };
        if is_link(&meta) {
            return Err(Refusal::Link);
        }
        let expected_file = step == place.path && place.action == Action::File;
        let right_kind = if expected_file {
            meta.is_file()
        } else {
            meta.is_dir()
        };
        if !right_kind {
            return Err(Refusal::Missing);
        }
    }
    Ok(())
}

/// The top of a disk: `/`, or `C:\`.
fn is_top(path: &Path) -> bool {
    path.components()
        .all(|c| matches!(c, Component::RootDir | Component::Prefix(_)))
}

/// A link, or on Windows any reparse point (junctions and mount points included).
pub(crate) fn is_link(meta: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

/// Linux: folders only root can clean, each with what cleans it.
pub(crate) fn linux_places() -> Vec<Place> {
    let place = |path: &str, action| Place {
        path: PathBuf::from(path),
        action,
    };
    vec![
        place(
            "/var/log/journal",
            Action::Tool {
                name: "journalctl",
                args: &["--vacuum-time=7d"],
                fallback: None,
            },
        ),
        place(
            "/var/cache/apt/archives",
            Action::Tool {
                name: "apt-get",
                args: &["clean"],
                fallback: catalog_sweep(catalog::linux(), "/var/cache/apt/archives"),
            },
        ),
        place(
            "/var/cache/dnf",
            Action::Tool {
                name: "dnf",
                args: &["clean", "packages"],
                fallback: catalog_sweep(catalog::linux(), "/var/cache/dnf"),
            },
        ),
        place(
            "/var/cache/pacman/pkg",
            Action::Tool {
                name: "paccache",
                args: &["-rk2"],
                fallback: catalog_sweep(catalog::linux(), "/var/cache/pacman/pkg"),
            },
        ),
        // Everyone's files, so only what the system itself would take: untouched for a
        // month, as systemd's own cleanup of /var/tmp does.
        place(
            "/var/tmp",
            Action::Sweep(Sweep {
                min_age_hours: 30 * 24,
                keep: &[],
                mine_only: false,
            }),
        ),
    ]
}

/// Windows: the catalog's places inside the Windows folder, cleaned as the catalog says.
/// `windows` is the real Windows folder.
pub(crate) fn windows_places(windows: &Path) -> Vec<Place> {
    const INSIDE: [&str; 8] = [
        "Temp",
        "Prefetch",
        "SoftwareDistribution/Download",
        "ServiceProfiles/NetworkService/AppData/Local/Microsoft/Windows/DeliveryOptimization/Cache",
        "Logs/CBS",
        "Minidump",
        "MEMORY.DMP",
        "LiveKernelReports",
    ];
    let catalog = catalog::windows();
    INSIDE
        .iter()
        .filter_map(|rest| {
            let mut path = windows.to_path_buf();
            path.extend(rest.split('/'));
            let sweep = catalog_sweep(catalog.clone(), &format!("$WINDIR/{rest}"));
            let action = match (*rest, sweep) {
                ("SoftwareDistribution/Download", Some(s)) => Action::WindowsUpdate(s),
                (_, Some(s)) => Action::Sweep(s),
                ("MEMORY.DMP", None) => Action::File,
                _ => return None,
            };
            Some(Place { path, action })
        })
        .collect()
}

fn catalog_sweep(list: Vec<catalog::Location>, path: &str) -> Option<Sweep> {
    list.into_iter()
        .find(|l| l.path == path)
        .and_then(|l| l.sweep)
}

/// The Windows folder of this computer as the system reports it, the one shared by every
/// user, never an environment variable the person could change.
#[cfg(windows)]
fn windows_folder() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer is valid for its whole length, which is what we pass.
    let len = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    let len = usize::try_from(len).ok()?;
    if len == 0 || len >= buffer.len() {
        return None;
    }
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len]));
    path.is_absolute().then_some(path)
}

#[cfg(not(windows))]
fn windows_folder() -> Option<PathBuf> {
    None
}
