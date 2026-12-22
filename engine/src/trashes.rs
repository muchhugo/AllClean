//! The Trash folders on this computer (the Recycle Bin on Windows), with their size, and
//! emptying them for good.
//!
//! Only Trash folders this module lists itself are ever emptied: each id in a request is
//! checked against a fresh listing. On macOS and Linux the contents are removed and the
//! folders themselves stay; links inside are removed as links, never followed.

use serde::{Deserialize, Serialize};

use crate::l10n::Lang;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrashesRequest {
    pub lang: Lang,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: the mounted volumes to look at, in place of the system's.
    pub volumes: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TrashKind {
    /// The person's own Trash.
    Home,
    /// The Trash of another disk or a pen drive.
    Volume,
    /// The Recycle Bin of one Windows drive.
    RecycleBin,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashBin {
    /// What to send back to empty it: the folder, or the drive (like `C:\`) on Windows.
    pub id: String,
    pub name: String,
    pub kind: TrashKind,
    /// Where the Trash is: its folder, or the drive on Windows.
    pub path: String,
    /// The disk it belongs to, when it is not the person's own Trash.
    pub volume: Option<String>,
    /// Bytes on disk.
    pub size: u64,
    /// Things in it, counted the way the file manager shows them.
    pub items: u64,
    /// macOS only: the folder can't be read without Full Disk Access. Size and items are 0 then.
    pub needs_full_disk_access: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashesResult {
    pub trashes: Vec<TrashBin>,
    /// True when at least one Trash could not be read for lack of Full Disk Access.
    pub needs_full_disk_access: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EmptyTrashesRequest {
    /// Ids from a [`TrashesResult`].
    pub ids: Vec<String>,
    pub lang: Lang,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: the mounted volumes to look at, in place of the system's.
    pub volumes: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashFailure {
    pub id: String,
    pub message: String,
    /// Things still in that Trash afterwards.
    pub remaining_items: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyTrashesResult {
    pub freed_bytes: u64,
    /// Ids now empty.
    pub emptied: Vec<String>,
    pub failed: Vec<TrashFailure>,
    /// Ids that are not a Trash this engine lists: left alone.
    pub refused: Vec<String>,
    pub needs_full_disk_access: bool,
}

/// Lists every Trash folder this engine knows how to empty.
pub fn list_trashes(request: &TrashesRequest) -> TrashesResult {
    platform::list(request)
}

/// Empties the chosen Trash folders for good.
pub fn empty_trashes(request: &EmptyTrashesRequest) -> EmptyTrashesResult {
    platform::empty(request)
}

#[cfg(unix)]
use unix as platform;

#[cfg(unix)]
pub(crate) mod unix {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::fsutil;

    /// How a Trash folder keeps its contents.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum Layout {
        /// macOS: everything right inside the folder.
        Flat,
        /// Linux (freedesktop.org): `files/` with the things, `info/` with where they came from.
        Xdg,
    }

    /// A Trash folder found on disk.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) struct Folder {
        pub root: PathBuf,
        pub kind: TrashKind,
        pub volume: Option<PathBuf>,
        pub layout: Layout,
    }

    /// The folders whose children are the Trash's contents.
    fn content_dirs(folder: &Folder) -> Vec<PathBuf> {
        match folder.layout {
            Layout::Flat => vec![folder.root.clone()],
            Layout::Xdg => ["files", "info", "expunged"]
                .iter()
                .map(|d| folder.root.join(d))
                .filter(|d| fsutil::is_real_dir(d))
                .collect(),
        }
    }

    fn count_items(folder: &Folder) -> u64 {
        let listed = match folder.layout {
            Layout::Flat => fsutil::children(&folder.root),
            Layout::Xdg => fsutil::children(&folder.root.join("files")),
        };
        listed
            .iter()
            .filter(|p| fsutil::file_name(p) != ".DS_Store")
            .count() as u64
    }

    fn is_unreadable(dir: &Path) -> bool {
        matches!(std::fs::read_dir(dir), Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied)
    }

    pub(crate) fn display_name(folder: &Folder, lang: Lang) -> String {
        let trash = lang.tr("Lixeira", "Trash", "Papelera");
        let Some(volume) = &folder.volume else {
            return trash.to_string();
        };
        let disk = match fsutil::file_name(volume) {
            name if name.is_empty() => volume.display().to_string(),
            name => name,
        };
        match lang {
            Lang::Pt => format!("{trash} de {disk}"),
            Lang::En => format!("{trash} on {disk}"),
            Lang::Es => format!("{trash} de {disk}"),
        }
    }

    fn describe(folder: &Folder, lang: Lang) -> TrashBin {
        let locked = is_unreadable(&folder.root);
        let (size, items) = if locked {
            (0, 0)
        } else {
            (fsutil::measure(&folder.root).0, count_items(folder))
        };
        TrashBin {
            id: folder.root.to_string_lossy().into_owned(),
            name: display_name(folder, lang),
            kind: folder.kind,
            path: folder.root.to_string_lossy().into_owned(),
            volume: folder
                .volume
                .as_ref()
                .map(|v| v.to_string_lossy().into_owned()),
            size,
            items,
            needs_full_disk_access: locked && cfg!(target_os = "macos"),
        }
    }

    /// Deletes one thing for good. A link is removed itself, never what it points to.
    fn remove(path: &Path) -> std::io::Result<()> {
        let meta = std::fs::symlink_metadata(path)?;
        if meta.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        }
    }

    /// Removes everything inside the Trash and keeps its folders. Returns how many things
    /// could not be removed.
    fn empty_folder(folder: &Folder) -> usize {
        if !fsutil::is_real_dir(&folder.root) {
            return 1;
        }
        let mut failures = 0;
        for dir in content_dirs(folder) {
            for child in fsutil::children(&dir) {
                if remove(&child).is_err() && fsutil::exists(&child) {
                    failures += 1;
                }
            }
        }
        if folder.layout == Layout::Xdg {
            let cache = folder.root.join("directorysizes");
            if std::fs::symlink_metadata(&cache).is_ok_and(|m| !m.is_dir()) {
                let _ = std::fs::remove_file(cache);
            }
        }
        failures
    }

    /// The folders listed for this request, home and volumes resolved the same way each time.
    fn folders_for(home: Option<&str>, volumes: Option<&[String]>) -> Vec<Folder> {
        let system_home = home.is_none();
        let home = home.map(PathBuf::from).unwrap_or_else(fsutil::home);
        let volumes: Vec<PathBuf> = match volumes {
            Some(list) => list.iter().map(PathBuf::from).collect(),
            None => mounted_volumes(),
        };
        let mut folders = home_folder(&home, system_home)
            .into_iter()
            .collect::<Vec<_>>();
        let uid = uid();
        for volume in volumes {
            for folder in volume_folders(&volume, uid) {
                let real = fsutil::real_path(&folder.root);
                if !folders.iter().any(|f| fsutil::real_path(&f.root) == real) {
                    folders.push(folder);
                }
            }
        }
        folders
    }

    pub fn list(request: &TrashesRequest) -> TrashesResult {
        let trashes: Vec<TrashBin> =
            folders_for(request.home.as_deref(), request.volumes.as_deref())
                .iter()
                .map(|f| describe(f, request.lang))
                .collect();
        TrashesResult {
            needs_full_disk_access: trashes.iter().any(|t| t.needs_full_disk_access),
            trashes,
        }
    }

    pub fn empty(request: &EmptyTrashesRequest) -> EmptyTrashesResult {
        let folders = folders_for(request.home.as_deref(), request.volumes.as_deref());
        let mut result = EmptyTrashesResult::default();
        for id in &request.ids {
            let Some(folder) = folders.iter().find(|f| f.root.as_os_str() == id.as_str()) else {
                result.refused.push(id.clone());
                continue;
            };
            if is_unreadable(&folder.root) {
                result.needs_full_disk_access |= cfg!(target_os = "macos");
                result.failed.push(TrashFailure {
                    id: id.clone(),
                    message: "permission denied".into(),
                    remaining_items: 0,
                });
                continue;
            }
            let before = fsutil::measure(&folder.root).0;
            let failures = empty_folder(folder);
            let after = fsutil::measure(&folder.root).0;
            result.freed_bytes += before.saturating_sub(after);
            if failures == 0 {
                result.emptied.push(id.clone());
            } else {
                result.failed.push(TrashFailure {
                    id: id.clone(),
                    message: format!("{failures} item(s) could not be removed"),
                    remaining_items: count_items(folder),
                });
            }
        }
        result
    }

    pub fn uid() -> u32 {
        // SAFETY: getuid has no preconditions and cannot fail.
        unsafe { libc::getuid() }
    }

    /// A real folder (not a link) owned by `uid`.
    fn owned_dir(path: &Path, uid: u32) -> bool {
        std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.uid() == uid)
    }

    /// The person's own Trash. `system_home` honours `$XDG_DATA_HOME` on Linux.
    pub fn home_folder(home: &Path, system_home: bool) -> Option<Folder> {
        let (root, layout) = if cfg!(target_os = "macos") {
            (home.join(".Trash"), Layout::Flat)
        } else {
            let data = std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| system_home && p.is_absolute())
                .unwrap_or_else(|| home.join(".local/share"));
            (data.join("Trash"), Layout::Xdg)
        };
        fsutil::is_real_dir(&root).then_some(Folder {
            root,
            kind: TrashKind::Home,
            volume: None,
            layout,
        })
    }

    /// The person's Trash folders on one mounted volume.
    pub fn volume_folders(volume: &Path, uid: u32) -> Vec<Folder> {
        let folder = |root: PathBuf, layout| Folder {
            root,
            kind: TrashKind::Volume,
            volume: Some(volume.to_path_buf()),
            layout,
        };
        if cfg!(target_os = "macos") {
            let root = volume.join(".Trashes").join(uid.to_string());
            return if owned_dir(&root, uid) {
                vec![folder(root, Layout::Flat)]
            } else {
                Vec::new()
            };
        }
        let mut found = Vec::new();
        // A shared `.Trash` must be a real folder with the sticky bit, as the spec asks.
        let shared = volume.join(".Trash");
        let sticky = std::fs::symlink_metadata(&shared)
            .is_ok_and(|m| m.is_dir() && m.permissions().mode() & 0o1000 != 0);
        if sticky && owned_dir(&shared.join(uid.to_string()), uid) {
            found.push(folder(shared.join(uid.to_string()), Layout::Xdg));
        }
        let own = volume.join(format!(".Trash-{uid}"));
        if owned_dir(&own, uid) {
            found.push(folder(own, Layout::Xdg));
        }
        found
    }

    /// File systems a person keeps files on. Everything else in the mount table is virtual.
    const REAL_FILE_SYSTEMS: &[&str] = &[
        "ext2", "ext3", "ext4", "btrfs", "xfs", "vfat", "exfat", "ntfs", "ntfs3", "fuseblk",
        "f2fs", "hfsplus", "apfs", "zfs", "jfs", "reiserfs", "nilfs2", "bcachefs", "udf",
    ];

    /// File systems kept in memory, like a `/tmp` on tmpfs. What goes to the Trash from
    /// there lands in a Trash on that same file system (`/tmp/.Trash-1000`) and takes the
    /// same memory until it is emptied, so that Trash is listed too.
    const MEMORY_FILE_SYSTEMS: &[&str] = &["tmpfs"];

    /// Mount points from a Linux mount table (`/proc/self/mounts`) that can hold a Trash.
    pub fn parse_mounts(text: &str) -> Vec<PathBuf> {
        text.lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                let point = fields.nth(1)?;
                let kind = fields.next()?;
                (REAL_FILE_SYSTEMS.contains(&kind) || MEMORY_FILE_SYSTEMS.contains(&kind))
                    .then(|| PathBuf::from(unescape_mount(point)))
            })
            .collect()
    }

    /// The mount table writes a space as `\040`, a tab as `\011` and so on.
    fn unescape_mount(field: &str) -> String {
        let bytes = field.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            let octal = bytes
                .get(i + 1..i + 4)
                .filter(|d| bytes[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
            match octal.and_then(|d| u8::from_str_radix(std::str::from_utf8(d).ok()?, 8).ok()) {
                Some(value) => {
                    out.push(value);
                    i += 4;
                }
                None => {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    pub fn mounted_volumes() -> Vec<PathBuf> {
        if cfg!(target_os = "macos") {
            // The startup disk shows up in /Volumes as a link to "/", which is skipped.
            return fsutil::children(Path::new("/Volumes"))
                .into_iter()
                .filter(|p| fsutil::is_real_dir(p))
                .collect();
        }
        std::fs::read_to_string("/proc/self/mounts")
            .map(|t| parse_mounts(&t))
            .unwrap_or_default()
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::S_OK;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    use windows_sys::Win32::UI::Shell::{
        SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW, SHQUERYRBINFO,
        SHQueryRecycleBinW,
    };

    use super::*;
    use crate::winreg::wide;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    /// Local drives, like `C:\`. Network and CD drives have no Recycle Bin to empty.
    fn drives() -> Vec<String> {
        // SAFETY: no arguments; returns a bit mask of drive letters.
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|bit| mask & (1 << bit) != 0)
            .map(|bit| format!("{}:\\", (b'A' + bit) as char))
            .filter(|root| {
                let wide_root = wide(root);
                // SAFETY: `wide_root` is a zero-ended UTF-16 string.
                let kind = unsafe { GetDriveTypeW(wide_root.as_ptr()) };
                kind == DRIVE_FIXED || kind == DRIVE_REMOVABLE
            })
            .collect()
    }

    /// Size and item count of one drive's Recycle Bin.
    fn query(root: &str) -> Option<(u64, u64)> {
        let wide_root = wide(root);
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `wide_root` is zero-ended and `info` has its size filled in.
        let status = unsafe { SHQueryRecycleBinW(wide_root.as_ptr(), &mut info) };
        let (size, items) = (info.i64Size, info.i64NumItems);
        (status == S_OK).then(|| (size.max(0) as u64, items.max(0) as u64))
    }

    fn describe_drive(root: &str, lang: Lang) -> Option<TrashBin> {
        let (size, items) = query(root)?;
        let letters = root.trim_end_matches('\\');
        let bin = lang.tr("Lixeira", "Recycle Bin", "Papelera de reciclaje");
        Some(TrashBin {
            id: root.to_string(),
            name: format!("{bin} ({letters})"),
            kind: TrashKind::RecycleBin,
            path: root.to_string(),
            volume: Some(root.to_string()),
            size,
            items,
            needs_full_disk_access: false,
        })
    }

    pub fn list(request: &TrashesRequest) -> TrashesResult {
        TrashesResult {
            trashes: drives()
                .iter()
                .filter_map(|d| describe_drive(d, request.lang))
                .collect(),
            needs_full_disk_access: false,
        }
    }

    pub fn empty(request: &EmptyTrashesRequest) -> EmptyTrashesResult {
        let listed = list(&TrashesRequest {
            lang: request.lang,
            ..TrashesRequest::default()
        });
        let mut result = EmptyTrashesResult::default();
        for id in &request.ids {
            let Some(bin) = listed.trashes.iter().find(|t| &t.id == id) else {
                result.refused.push(id.clone());
                continue;
            };
            let wide_root = wide(&bin.id);
            let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
            // SAFETY: no window; `wide_root` is a zero-ended drive root from our own listing.
            let status =
                unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), wide_root.as_ptr(), flags) };
            let (after, remaining) = query(&bin.id).unwrap_or((bin.size, bin.items));
            result.freed_bytes += bin.size.saturating_sub(after);
            // Emptying a bin that is already empty reports an error; what counts is the result.
            if remaining == 0 {
                result.emptied.push(id.clone());
            } else {
                result.failed.push(TrashFailure {
                    id: id.clone(),
                    message: format!("SHEmptyRecycleBinW returned 0x{status:08X}"),
                    remaining_items: remaining,
                });
            }
        }
        result
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn reads_real_disks_from_the_mount_table() {
        let text = "proc /proc proc rw 0 0\n/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /media/a/PEN\\040DRIVE vfat rw 0 0\nudev /dev devtmpfs rw 0 0\n";
        assert_eq!(
            unix::parse_mounts(text),
            [PathBuf::from("/"), PathBuf::from("/media/a/PEN DRIVE")]
        );
    }

    /// Things from a `/tmp` kept in memory go to `/tmp/.Trash-<uid>`, and only emptying
    /// that Trash gives the memory back, so the Trash bins page must list it.
    #[test]
    fn lists_the_trash_of_a_tmp_kept_in_memory() {
        let text = "/dev/sda1 / ext4 rw 0 0\ntmpfs /tmp tmpfs rw,nosuid 0 0\n";
        assert_eq!(
            unix::parse_mounts(text),
            [PathBuf::from("/"), PathBuf::from("/tmp")]
        );
    }

    #[test]
    fn names_say_which_disk() {
        let folder = unix::Folder {
            root: PathBuf::from("/media/a/PEN/.Trash-1000"),
            kind: TrashKind::Volume,
            volume: Some(PathBuf::from("/media/a/PEN")),
            layout: unix::Layout::Xdg,
        };
        assert_eq!(unix::display_name(&folder, Lang::Pt), "Lixeira de PEN");
        assert_eq!(unix::display_name(&folder, Lang::En), "Trash on PEN");
        let home = unix::Folder {
            volume: None,
            ..folder
        };
        assert_eq!(unix::display_name(&home, Lang::Es), "Papelera");
    }
}
