use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::file_id;

/// The time now. Tests can move it ahead, since the time a file arrived (its status change
/// time on a Mac or Linux) can't be set back to make it look old.
pub fn now() -> SystemTime {
    SystemTime::now() + clock::ahead()
}

#[cfg(not(test))]
mod clock {
    pub fn ahead() -> std::time::Duration {
        std::time::Duration::ZERO
    }
}

#[cfg(test)]
pub(crate) mod clock {
    use std::cell::Cell;
    use std::time::Duration;

    thread_local! {
        static AHEAD: Cell<Duration> = const { Cell::new(Duration::ZERO) };
    }

    pub fn ahead() -> Duration {
        AHEAD.with(Cell::get)
    }

    /// Runs `f` with [`super::now`] moved `by` ahead, on this thread only.
    pub fn moved_ahead<T>(by: Duration, f: impl FnOnce() -> T) -> T {
        let before = AHEAD.with(|a| a.replace(by));
        let out = f();
        AHEAD.with(|a| a.set(before));
        out
    }
}

/// The disk (device) a file is on, from its own metadata, links not followed. None where
/// the system doesn't say (Windows, whose mounted folders are links the walks don't follow).
pub fn device_of(path: &Path, meta: &Metadata) -> Option<u64> {
    #[cfg(test)]
    if let Some(device) = other_device::of(path) {
        return Some(device);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        Some(meta.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = (path, meta);
        None
    }
}

/// A walk's entry is on the disk the walk started on. Something whose metadata can't be
/// read is not, so it is left alone.
pub fn on_device(entry: &walkdir::DirEntry, device: Option<u64>) -> bool {
    entry
        .metadata()
        .is_ok_and(|meta| device_of(entry.path(), &meta) == device)
}

/// The disk `path` itself is on, as [`device_of`] says.
pub fn device_of_path(path: &Path) -> Option<u64> {
    fs::symlink_metadata(path)
        .ok()
        .and_then(|meta| device_of(path, &meta))
}

/// Tests can't mount a disk, so they can say a folder is one instead.
#[cfg(test)]
pub(crate) mod other_device {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    thread_local! {
        static MOUNTED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    }

    pub fn of(path: &Path) -> Option<u64> {
        MOUNTED.with(|m| {
            m.borrow()
                .iter()
                .any(|p| path.starts_with(p))
                .then_some(u64::MAX)
        })
    }

    /// Runs `f` with `folder` seen as another disk mounted there, on this thread only.
    pub fn mounted_at<T>(folder: &Path, f: impl FnOnce() -> T) -> T {
        MOUNTED.with(|m| m.borrow_mut().push(folder.to_path_buf()));
        let out = f();
        MOUNTED.with(|m| m.borrow_mut().retain(|p| p != folder));
        out
    }
}

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Turns "~/x" into a full path under `home`. Other paths are returned as they are.
pub fn expand(raw: &str, home: &Path) -> PathBuf {
    let raw = raw.trim();
    if raw == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

/// Shows a path with "~" in place of the home folder.
pub fn tilde(path: &Path, home: &Path) -> String {
    if path == home {
        return "~".into();
    }
    match path.strip_prefix(home) {
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub fn children(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).collect(),
        Err(_) => Vec::new(),
    }
}

/// A real folder, not a link to one.
pub fn is_real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

/// A file, not a folder or a link.
pub fn is_regular_file(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
}

pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// The path as text, or `None` when its name isn't valid Unicode (possible on Linux and
/// Windows). Such a path can't make the round trip through the interface: the lossy text
/// names a file that doesn't exist, so a clean would find it "already gone".
pub fn utf8_path(p: &Path) -> Option<String> {
    p.to_str().map(str::to_string)
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn extension(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Space a file really takes on disk.
pub fn allocated(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

/// Total size on disk and the newest change inside. Links are not followed, and a file
/// with several names inside (hard links, as pnpm and some package stores make) counts once.
pub fn measure(target: &Path) -> (u64, Option<SystemTime>) {
    measure_until(target, &|| false)
}

/// Like [`measure`], but gives up early when `stop` returns true. Big folders
/// can take seconds, so a cancelled scan should not wait for them.
pub fn measure_until(target: &Path, stop: &dyn Fn() -> bool) -> (u64, Option<SystemTime>) {
    let Ok(top) = fs::symlink_metadata(target) else {
        return (0, None);
    };
    if !top.is_dir() {
        let size = if top.is_file() { allocated(&top) } else { 0 };
        return (size, top.modified().ok());
    }
    let mut total = 0u64;
    let mut newest = top.modified().ok();
    let mut seen_links = HashSet::new();
    // Another disk mounted inside is not part of the folder's size.
    let device = device_of(target, &top);
    for (index, entry) in walkdir::WalkDir::new(target)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| on_device(e, device))
        .flatten()
        .enumerate()
    {
        if index % 512 == 0 && stop() {
            break;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() && first_name(&meta, &mut seen_links) {
            total += allocated(&meta);
        }
        if let Ok(m) = meta.modified()
            && newest.is_none_or(|n| m > n)
        {
            newest = Some(m);
        }
    }
    (total, newest)
}

/// False for another name of a file already counted (a hard link to it).
fn first_name(meta: &Metadata, seen: &mut HashSet<(u64, u64)>) -> bool {
    file_id::hard_link_key(meta).is_none_or(|key| seen.insert(key))
}

pub fn days_since(date: Option<SystemTime>, now: SystemTime) -> i64 {
    match date {
        None => 9999,
        Some(d) => now
            .duration_since(d)
            .map(|x| (x.as_secs() / 86_400) as i64)
            .unwrap_or(0),
    }
}

pub fn unix_seconds(date: Option<SystemTime>) -> Option<f64> {
    date.and_then(|d| d.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
}

/// The path with links, junctions and short names resolved, in the plain form
/// other paths use. Parts that don't exist yet are kept as written, so a rule
/// for a folder that isn't there still lines up with the real path once it is.
pub fn real_path(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        if let Ok(real) = std::fs::canonicalize(current) {
            let mut out = strip_verbatim(real);
            out.extend(missing.iter().rev());
            return out;
        }
        match (current.parent(), current.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_os_string());
                current = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Windows returns `\\?\C:\…` from canonicalize; everything else uses `C:\…`,
/// and `Path::starts_with` treats the two as different.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\")
        && rest.as_bytes().get(1) == Some(&b':')
    {
        return PathBuf::from(rest);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn hard_links_inside_count_once() {
        let dir =
            std::env::temp_dir().join(format!("allclean-measure-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("store")).unwrap();
        fs::write(dir.join("store/blob"), vec![7u8; 64 * 1024]).unwrap();
        let one = measure(&dir.join("store/blob")).0;
        // pnpm-style: the same file linked into several projects inside one folder.
        for name in ["a", "b", "c", "d"] {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::hard_link(dir.join("store/blob"), dir.join(name).join("blob")).unwrap();
        }
        assert_eq!(measure(&dir).0, one);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_disk_mounted_inside_is_not_measured() {
        let dir = std::env::temp_dir().join(format!("allclean-measure-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("mnt")).unwrap();
        fs::write(dir.join("own.bin"), vec![1u8; 64 * 1024]).unwrap();
        fs::write(dir.join("mnt/big.bin"), vec![1u8; 1024 * 1024]).unwrap();
        let whole = measure(&dir).0;
        let own = other_device::mounted_at(&dir.join("mnt"), || measure(&dir).0);
        let _ = fs::remove_dir_all(&dir);
        assert!(whole >= 1024 * 1024);
        assert!(own < 1024 * 1024, "{own}");
    }

    #[test]
    fn real_path_keeps_missing_parts_and_plain_windows_form() {
        let base = std::env::temp_dir();
        let real_base = real_path(&base);
        assert_eq!(
            real_path(&base.join("allclean-missing/a/b")),
            real_base.join("allclean-missing/a/b")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\Users\a")),
            PathBuf::from(r"C:\Users\a")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\srv\share\x")),
            PathBuf::from(r"\\srv\share\x")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\Volume{1}\x")),
            PathBuf::from(r"\\?\Volume{1}\x")
        );
    }
}
