//! The disks a person would recognise: the system disk and any other mounted
//! drive or partition. Only reads; nothing here changes the disk.
//!
//! The same listing is the engine's own check when an interface asks to look
//! at, or clean inside, a disk other than the home folder: a path that is not
//! the root of a mounted non-system volume here is never taken on trust.

use std::path::{Component, Path, PathBuf};

use crate::fsutil;
use crate::l10n::Lang;
use crate::model::{Volume, VolumesRequest, VolumesResult};

/// More than this is not a list a person reads, and it keeps an odd system from flooding the output.
const MAX_VOLUMES: usize = 64;

/// Lists the mounted disks, the system disk first.
pub fn list_volumes(request: &VolumesRequest) -> VolumesResult {
    VolumesResult {
        volumes: mounted(request.lang),
    }
}

/// Mounted disks, the system disk first, then by path.
pub fn mounted(lang: Lang) -> Vec<Volume> {
    let mut list = imp::mounted(lang);
    list.sort_by(|a, b| {
        b.is_system
            .cmp(&a.is_system)
            .then_with(|| a.path.cmp(&b.path))
    });
    list.dedup_by(|a, b| a.path == b.path);
    list.truncate(MAX_VOLUMES);
    list
}

/// The real roots of the mounted volumes that are not the system disk.
pub fn external_roots() -> Vec<PathBuf> {
    mounted(Lang::En)
        .into_iter()
        .filter(|v| !v.is_system)
        .map(|v| fsutil::real_path(Path::new(&v.path)))
        .collect()
}

/// The roots asked for that really are mounted non-system volumes right now.
/// Anything else is dropped, so a made-up path can never widen what is allowed.
pub fn validated(requested: &[String]) -> Vec<PathBuf> {
    if requested.is_empty() {
        return Vec::new();
    }
    select(requested, &external_roots())
}

/// Keeps the requested roots found in `known` (already real paths), each once.
pub(crate) fn select(requested: &[String], known: &[PathBuf]) -> Vec<PathBuf> {
    let mut chosen: Vec<PathBuf> = Vec::new();
    for raw in requested.iter().take(MAX_VOLUMES) {
        let Some(path) = clean_absolute(raw) else {
            continue;
        };
        let real = fsutil::real_path(&path);
        if known.contains(&real) && !chosen.contains(&real) {
            chosen.push(real);
        }
    }
    chosen
}

/// A path that came in as text: absolute, with no `.` or `..` steps and no NUL.
pub fn clean_absolute(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains('\0') {
        return None;
    }
    let path = PathBuf::from(raw);
    let has_steps = path
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir));
    (path.is_absolute() && !has_steps).then_some(path)
}

#[cfg(unix)]
fn system_disk_name(lang: Lang) -> String {
    lang.tr("Disco do sistema", "System disk", "Disco del sistema")
        .to_string()
}

#[cfg(any(target_os = "linux", test))]
mod mount_table {
    //! Reads `/proc/self/mounts`, keeping the mounts a person would call a disk.

    /// Filesystems that are not a disk: kernel views, memory, images and network shares.
    const NOT_A_DISK: &[&str] = &[
        "proc",
        "sysfs",
        "devtmpfs",
        "devpts",
        "tmpfs",
        "ramfs",
        "overlay",
        "squashfs",
        "cgroup",
        "cgroup2",
        "securityfs",
        "debugfs",
        "tracefs",
        "configfs",
        "fusectl",
        "mqueue",
        "hugetlbfs",
        "pstore",
        "bpf",
        "autofs",
        "binfmt_misc",
        "efivarfs",
        "nsfs",
        "iso9660",
        "udf",
        "nfs",
        "nfs4",
        "cifs",
        "smb3",
        "fuse.sshfs",
        "fuse.gvfsd-fuse",
        "fuse.portal",
    ];

    /// Mounted strictly inside one of these.
    const USER_PLACES: &[&str] = &["/media", "/run/media", "/mnt"];

    #[derive(Debug, PartialEq, Eq)]
    pub struct Mount {
        pub device: String,
        pub mount_point: String,
        pub fs_type: String,
    }

    /// Every line of the table, with `\040`-style escapes decoded.
    pub fn parse(text: &str) -> Vec<Mount> {
        text.lines()
            .filter_map(|line| {
                let mut fields = line.split_whitespace();
                Some(Mount {
                    device: decode(fields.next()?),
                    mount_point: decode(fields.next()?),
                    fs_type: fields.next()?.to_string(),
                })
            })
            .collect()
    }

    /// The disks other than `/`. A later mount on the same place hides the earlier one.
    pub fn user_mounts(text: &str) -> Vec<Mount> {
        let mut kept: Vec<Mount> = Vec::new();
        for mount in parse(text) {
            kept.retain(|m| m.mount_point != mount.mount_point);
            if is_user_mount(&mount) {
                kept.push(mount);
            }
        }
        kept
    }

    fn is_user_mount(mount: &Mount) -> bool {
        let block_device =
            mount.device.starts_with("/dev/") && !mount.device.starts_with("/dev/loop");
        block_device
            && !NOT_A_DISK.contains(&mount.fs_type.as_str())
            && super::clean_absolute(&mount.mount_point).is_some()
            && is_user_place(&mount.mount_point)
    }

    fn is_user_place(mount_point: &str) -> bool {
        mount_point == "/home"
            || USER_PLACES.iter().any(|place| {
                mount_point
                    .strip_prefix(place)
                    .is_some_and(|rest| rest.len() > 1 && rest.starts_with('/'))
            })
    }

    /// True for the places where desktops mount drives that come and go.
    pub fn is_removable_place(mount_point: &str) -> bool {
        mount_point != "/home" && is_user_place(mount_point)
    }

    /// Undoes the octal escapes the kernel writes for space, tab, newline and backslash.
    fn decode(field: &str) -> String {
        let bytes = field.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            let escape = bytes.get(i + 1..i + 4).filter(|_| bytes[i] == b'\\');
            match escape.and_then(octal) {
                Some(byte) => {
                    out.push(byte);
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

    fn octal(digits: &[u8]) -> Option<u8> {
        let text = std::str::from_utf8(digits).ok()?;
        u8::from_str_radix(text, 8).ok()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    use super::mount_table;
    use crate::fsutil;
    use crate::l10n::Lang;
    use crate::model::Volume;

    pub fn mounted(lang: Lang) -> Vec<Volume> {
        let mut list: Vec<Volume> =
            volume_at(Path::new("/"), super::system_disk_name(lang), true, false)
                .into_iter()
                .collect();
        let table = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
        for mount in mount_table::user_mounts(&table) {
            let path = Path::new(&mount.mount_point);
            let removable = mount_table::is_removable_place(&mount.mount_point)
                || is_removable_device(&mount.device);
            list.extend(volume_at(path, fsutil::file_name(path), false, removable));
        }
        list
    }

    fn volume_at(path: &Path, name: String, is_system: bool, removable: bool) -> Option<Volume> {
        let (total_bytes, free_bytes) = space(path)?;
        Some(Volume {
            name,
            path: path.to_string_lossy().into_owned(),
            total_bytes,
            free_bytes,
            is_system,
            is_removable_or_external: removable,
        })
    }

    /// Total and free bytes of the filesystem holding `path`.
    // The statvfs fields are 32-bit on some targets, so the conversions are not useless there.
    #[allow(clippy::useless_conversion)]
    fn space(path: &Path) -> Option<(u64, u64)> {
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: an all-zero statvfs is a valid value to be overwritten.
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is a valid C string and `stat` is a writable statvfs.
        if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        let block = u64::from(stat.f_frsize);
        Some((
            u64::from(stat.f_blocks).saturating_mul(block),
            u64::from(stat.f_bavail).saturating_mul(block),
        ))
    }

    /// Asks the kernel whether the disk behind `/dev/<name>` is removable or plugged in by USB.
    fn is_removable_device(device: &str) -> bool {
        let Some(name) = device.strip_prefix("/dev/") else {
            return false;
        };
        if name.is_empty() || name.contains('/') {
            return false;
        }
        let Ok(real) = std::fs::canonicalize(Path::new("/sys/class/block").join(name)) else {
            return false;
        };
        if real.to_string_lossy().contains("/usb") {
            return true;
        }
        let flag = |dir: &Path| {
            std::fs::read_to_string(dir.join("removable")).is_ok_and(|t| t.trim() == "1")
        };
        flag(&real) || real.parent().is_some_and(flag)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use crate::fsutil;
    use crate::l10n::Lang;
    use crate::model::Volume;

    /// Parts of the system disk that show up in /Volumes on some versions.
    const SYSTEM_VOLUME_NAMES: &[&str] = &["Data", "Preboot", "Recovery", "VM", "Update", "xarts"];

    struct FsInfo {
        mount_point: PathBuf,
        flags: u32,
        total: u64,
        free: u64,
    }

    pub fn mounted(lang: Lang) -> Vec<Volume> {
        let mut list = Vec::new();
        if let Some(info) = fs_info(Path::new("/")) {
            let name = root_name().unwrap_or_else(|| super::system_disk_name(lang));
            list.push(volume(Path::new("/"), name, &info, true));
        }
        for entry in fsutil::children(Path::new("/Volumes")) {
            if let Some(v) = external(&entry) {
                list.push(v);
            }
        }
        list
    }

    fn external(path: &Path) -> Option<Volume> {
        let name = fsutil::file_name(path);
        if name.starts_with('.') || SYSTEM_VOLUME_NAMES.contains(&name.as_str()) {
            return None;
        }
        // The system disk appears here as a link to `/`.
        if !fsutil::is_real_dir(path) {
            return None;
        }
        let info = fs_info(path)?;
        let hidden = info.flags & libc::MNT_DONTBROWSE as u32 != 0;
        let local = info.flags & libc::MNT_LOCAL as u32 != 0;
        let is_mount = info.mount_point == path;
        (is_mount && local && !hidden).then(|| volume(path, name, &info, false))
    }

    fn volume(path: &Path, name: String, info: &FsInfo, is_system: bool) -> Volume {
        Volume {
            name,
            path: path.to_string_lossy().into_owned(),
            total_bytes: info.total,
            free_bytes: info.free,
            is_system,
            is_removable_or_external: !is_system,
        }
    }

    /// The name Finder shows for the system disk, read from its link in /Volumes.
    fn root_name() -> Option<String> {
        fsutil::children(Path::new("/Volumes"))
            .into_iter()
            .find(|p| std::fs::read_link(p).is_ok_and(|t| t == Path::new("/")))
            .map(|p| fsutil::file_name(&p))
    }

    fn fs_info(path: &Path) -> Option<FsInfo> {
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        // SAFETY: an all-zero statfs is a valid value to be overwritten.
        let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is a valid C string and `stat` is a writable statfs.
        if unsafe { libc::statfs(c.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        // SAFETY: the system writes a NUL-terminated string into f_mntonname; the
        // last byte is forced to NUL so the read can never run past the array.
        stat.f_mntonname[stat.f_mntonname.len() - 1] = 0;
        let mount = unsafe { CStr::from_ptr(stat.f_mntonname.as_ptr()) };
        let block = u64::from(stat.f_bsize);
        Some(FsInfo {
            mount_point: PathBuf::from(mount.to_string_lossy().into_owned()),
            flags: stat.f_flags,
            total: stat.f_blocks.saturating_mul(block),
            free: stat.f_bavail.saturating_mul(block),
        })
    }
}

#[cfg(windows)]
mod imp {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

    use crate::l10n::Lang;
    use crate::model::Volume;

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const MAX_PATH: usize = 261;

    pub fn mounted(lang: Lang) -> Vec<Volume> {
        // SAFETY: takes no arguments and only returns a bit mask.
        let mask = unsafe { GetLogicalDrives() };
        let system = system_drive_letter();
        (0..26u8)
            .filter(|i| mask & (1u32 << i) != 0)
            .filter_map(|i| drive(b'A' + i, system, lang))
            .collect()
    }

    fn drive(letter: u8, system: Option<u8>, lang: Lang) -> Option<Volume> {
        let root = format!("{}:\\", letter as char);
        let wide = wide(&root);
        // SAFETY: `wide` ends with a 0.
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if kind != DRIVE_FIXED && kind != DRIVE_REMOVABLE {
            return None;
        }
        // A card reader with no card in it has no space to report: leave it out.
        let (total_bytes, free_bytes) = space(&wide)?;
        let removable = kind == DRIVE_REMOVABLE;
        Some(Volume {
            name: display_name(&label(&wide), letter, removable, lang),
            path: root,
            total_bytes,
            free_bytes,
            is_system: system == Some(letter),
            is_removable_or_external: removable,
        })
    }

    fn display_name(label: &str, letter: u8, removable: bool, lang: Lang) -> String {
        let label = if !label.is_empty() {
            label
        } else if removable {
            lang.tr("Unidade removível", "Removable drive", "Unidad extraíble")
        } else {
            lang.tr("Disco local", "Local disk", "Disco local")
        };
        format!("{label} ({}:)", letter as char)
    }

    fn space(root: &[u16]) -> Option<(u64, u64)> {
        let (mut free, mut total, mut all_free) = (0u64, 0u64, 0u64);
        // SAFETY: `root` ends with a 0 and the three outputs are valid u64s.
        let ok =
            unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, &mut all_free) };
        (ok != 0).then_some((total, free))
    }

    fn label(root: &[u16]) -> String {
        let mut name = [0u16; MAX_PATH];
        // SAFETY: `root` ends with a 0; `name` is writable for its stated length and the
        // other outputs are optional and passed as null.
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                name.as_mut_ptr(),
                name.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 {
            return String::new();
        }
        from_wide(&name)
    }

    /// The letter of the drive that holds the Windows folder.
    fn system_drive_letter() -> Option<u8> {
        let mut buffer = [0u16; MAX_PATH];
        // SAFETY: `buffer` is writable for its stated length.
        let len = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
        if len == 0 || len as usize >= buffer.len() {
            return None;
        }
        let first = *buffer.first()?;
        u8::try_from(first)
            .ok()
            .filter(u8::is_ascii_alphabetic)
            .map(|b| b.to_ascii_uppercase())
    }

    fn wide(text: &str) -> Vec<u16> {
        Path::new(text)
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect()
    }

    fn from_wide(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end]).trim().to_string()
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    use crate::l10n::Lang;
    use crate::model::Volume;

    pub fn mounted(_lang: Lang) -> Vec<Volume> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
/dev/sda2 / ext4 rw,relatime 0 0
proc /proc proc rw 0 0
tmpfs /run tmpfs rw 0 0
/dev/sda3 /home ext4 rw 0 0
/dev/sdb1 /media/ana/My\\040Backup exfat rw 0 0
/dev/sdc1 /run/media/ana/USB vfat rw 0 0
/dev/sdd1 /mnt/data btrfs rw 0 0
/dev/loop3 /snap/core/123 squashfs ro 0 0
/dev/sda1 /boot/efi vfat rw 0 0
overlay /mnt/overlay overlay rw 0 0
//server/share /mnt/share cifs rw 0 0
/dev/sde1 /media ext4 rw 0 0
/dev/sdf1 /mnt/../etc ext4 rw 0 0
/dev/sr0 /media/ana/CD iso9660 ro 0 0
";

    #[test]
    fn keeps_only_disks_a_person_recognises() {
        let points: Vec<String> = mount_table::user_mounts(TABLE)
            .into_iter()
            .map(|m| m.mount_point)
            .collect();
        assert_eq!(
            points,
            [
                "/home",
                "/media/ana/My Backup",
                "/run/media/ana/USB",
                "/mnt/data"
            ]
        );
        assert!(mount_table::is_removable_place("/media/ana/USB"));
        assert!(mount_table::is_removable_place("/mnt/data"));
        assert!(!mount_table::is_removable_place("/home"));
    }

    #[test]
    fn a_later_mount_hides_the_earlier_one() {
        let table = "/dev/sdb1 /mnt/data ext4 rw 0 0\ntmpfs /mnt/data tmpfs rw 0 0\n";
        assert!(mount_table::user_mounts(table).is_empty());
        let table = "tmpfs /mnt/data tmpfs rw 0 0\n/dev/sdb1 /mnt/data ext4 rw 0 0\n";
        assert_eq!(mount_table::user_mounts(table).len(), 1);
    }

    #[test]
    fn decodes_escapes_and_ignores_broken_lines() {
        let parsed = mount_table::parse("/dev/sdb1 /media/a\\011b\\134c ext4 rw 0 0\nbroken\n");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].mount_point, "/media/a\tb\\c");
        assert_eq!(parsed[0].fs_type, "ext4");
    }

    #[test]
    fn clean_absolute_refuses_relative_and_steps() {
        assert!(clean_absolute("").is_none());
        assert!(clean_absolute("relative/path").is_none());
        assert!(clean_absolute("/media/a/../b").is_none());
        assert!(clean_absolute("/media/a\0b").is_none());
        #[cfg(unix)]
        assert_eq!(
            clean_absolute(" /media/a "),
            Some(PathBuf::from("/media/a"))
        );
        #[cfg(windows)]
        assert_eq!(clean_absolute("D:\\"), Some(PathBuf::from("D:\\")));
    }

    #[test]
    fn select_keeps_only_known_roots_once() {
        let base = fsutil::real_path(&std::env::temp_dir())
            .join(format!("allclean-volumes-{}", std::process::id()));
        let disk = base.join("disk");
        std::fs::create_dir_all(&disk).unwrap();
        let known = vec![fsutil::real_path(&disk)];
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let chosen = select(
            &[
                text(&disk),
                text(&disk),
                text(&base.join("other")),
                text(&disk.join("inside")),
                "relative".into(),
                text(&disk.join("..").join("disk")),
            ],
            &known,
        );
        assert_eq!(chosen, known);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn listing_is_sane_on_this_machine() {
        let list = mounted(Lang::Pt);
        assert!(list.iter().filter(|v| v.is_system).count() <= 1);
        if let Some(first) = list.first() {
            assert!(first.is_system || list.iter().all(|v| !v.is_system));
        }
        for v in &list {
            assert!(Path::new(&v.path).is_absolute(), "{}", v.path);
            assert!(v.free_bytes <= v.total_bytes, "{}", v.path);
        }
        assert!(validated(&[]).is_empty());
        assert!(validated(&["/".into()]).is_empty());
    }
}
