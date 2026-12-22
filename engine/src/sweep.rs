//! Folders that are cleaned from the inside, like the temporary folders.
//!
//! The folder itself stays, with its permissions. Only the entries directly inside it
//! that are old enough are offered, and the same test runs again right before each one
//! is removed, so what the scan measured is what the clean takes. Entries in use,
//! locked or not ours are skipped quietly: a temporary folder always holds a few.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::fsutil;

/// What may be taken from inside a swept folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sweep {
    /// Entries changed more recently than this are left alone: a running installer or
    /// app may be using them.
    pub min_age_hours: u32,
    /// Names inside the folder that are never touched (compared ignoring case).
    pub keep: &'static [&'static str],
    /// Only entries owned by the person running AllClean (Unix). For folders every user
    /// shares, like `/tmp`.
    pub mine_only: bool,
}

impl Sweep {
    pub const fn new(min_age_hours: u32) -> Sweep {
        Sweep {
            min_age_hours,
            keep: &[],
            mine_only: false,
        }
    }

    fn min_age(&self) -> Duration {
        Duration::from_secs(u64::from(self.min_age_hours) * 3600)
    }
}

/// One entry the sweep may take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    /// Bytes on disk, everything inside included.
    pub size: u64,
    /// The newest change inside.
    pub newest: Option<SystemTime>,
}

/// The entries directly in `dir` that `sweep` allows, as of `now`.
pub fn entries(dir: &Path, sweep: &Sweep, now: SystemTime, stop: &dyn Fn() -> bool) -> Vec<Entry> {
    let mut found = Vec::new();
    for child in fsutil::children(dir) {
        if stop() {
            break;
        }
        if let Some(entry) = judge(&child, sweep, now) {
            found.push(entry);
        }
    }
    found
}

/// What a sweep removed and what it left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub removed: usize,
    /// In use, locked, refused by the system or changed since the scan.
    pub skipped: usize,
    /// Bytes still there in entries that could only partly go, or not at all.
    pub kept_bytes: u64,
    /// Bytes that really went: each entry as measured right before it was removed, less
    /// what of it stayed. Entries skipped as too new or refused add nothing.
    pub removed_bytes: u64,
}

/// Removes the entries in `dir` that `sweep` allows right now and `allowed` agrees to.
/// `remove` does the removing (to the Trash or for good). A failure only skips that entry.
pub fn clean(
    dir: &Path,
    sweep: &Sweep,
    allowed: &dyn Fn(&Path) -> bool,
    remove: &dyn Fn(&Path) -> io::Result<()>,
) -> Outcome {
    let mut outcome = Outcome::default();
    for child in fsutil::children(dir) {
        if !is_candidate(&child, sweep) {
            continue;
        }
        // Judged again now: the scan may be minutes old, and a new installer may have
        // started writing here since.
        let Some(entry) = judge(&child, sweep, fsutil::now()).filter(|_| allowed(&child)) else {
            outcome.skipped += 1;
            continue;
        };
        if remove(&child).is_ok() && !fsutil::exists(&child) {
            outcome.removed += 1;
            outcome.removed_bytes += entry.size;
        } else {
            outcome.skipped += 1;
            let kept = fsutil::measure(&child).0;
            outcome.kept_bytes += kept;
            outcome.removed_bytes += entry.size.saturating_sub(kept);
        }
    }
    outcome
}

/// Deletes a file or folder for good, as much of it as the system lets go. Files that are
/// open or locked stay, and so do the folders holding them. Links are removed, never followed,
/// and another disk mounted inside is never entered: it stays, and so does the folder.
/// When something stays, the error is the first one a file gave, which says why.
pub fn remove_what_can_go(path: &Path) -> io::Result<()> {
    let device = fsutil::device_of_path(path);
    // Folders come before their contents here, so leaving out another disk skips just that
    // folder. (Asking walkdir for contents first would make the skip land on the folder
    // holding it and leave its later files behind.) Going backwards empties each folder
    // before removing it.
    let entries: Vec<walkdir::DirEntry> = walkdir::WalkDir::new(path)
        .follow_links(false)
        .follow_root_links(false)
        .into_iter()
        .filter_entry(|e| fsutil::on_device(e, device))
        .flatten()
        .collect();
    let mut first_error = None;
    for entry in entries.iter().rev() {
        let p = entry.path();
        if entry.file_type().is_dir() {
            let _ = std::fs::remove_dir(p);
        } else if let Err(error) = remove_file_or_link(p) {
            first_error.get_or_insert(error);
        }
    }
    if fsutil::exists(path) {
        Err(first_error.unwrap_or_else(|| io::Error::other("some files are in use")))
    } else {
        Ok(())
    }
}

fn remove_file_or_link(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        // A link to a folder (or a junction) on Windows is removed like a folder.
        Err(_) if cfg!(windows) && std::fs::remove_dir(path).is_ok() => Ok(()),
        Err(error) => {
            if cfg!(windows) && clear_read_only(path) {
                std::fs::remove_file(path)
            } else {
                Err(error)
            }
        }
    }
}

/// Windows refuses to delete a file marked read-only; temporary files often are.
fn clear_read_only(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let mut permissions = meta.permissions();
    if !permissions.readonly() {
        return false;
    }
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    std::fs::set_permissions(path, permissions).is_ok()
}

/// Cheap checks on the entry's name and owner.
fn is_candidate(path: &Path, sweep: &Sweep) -> bool {
    let name = fsutil::file_name(path);
    let lower = name.to_lowercase();
    if name.is_empty() || name.starts_with('.') || lower.starts_with("com.apple") {
        return false;
    }
    if sweep.keep.iter().any(|k| k.eq_ignore_ascii_case(&name)) {
        return false;
    }
    !sweep.mine_only || is_mine(path)
}

/// The entry, if the sweep may take it as of `now`.
fn judge(path: &Path, sweep: &Sweep, now: SystemTime) -> Option<Entry> {
    if !is_candidate(path, sweep) {
        return None;
    }
    let min_age = sweep.min_age();
    let mut size = 0u64;
    let mut newest: Option<SystemTime> = None;
    let mut device = None;
    for item in walkdir::WalkDir::new(path)
        .follow_links(false)
        .follow_root_links(false)
    {
        // Something inside can't be read: it could not all be removed either.
        // Links are measured as themselves, never followed.
        let item = item.ok()?;
        let meta = item.metadata().ok()?;
        // Another disk mounted inside: something is using it, and it isn't ours to clean.
        let here = fsutil::device_of(item.path(), &meta);
        if item.depth() == 0 {
            device = here;
        } else if here != device {
            return None;
        }
        // Sockets and pipes belong to a program that is running (an ssh agent, tmux).
        if is_live_endpoint(&meta) {
            return None;
        }
        if meta.is_file() {
            size += fsutil::allocated(&meta);
        }
        for time in [meta.modified().ok(), arrived(&meta)].into_iter().flatten() {
            if newest.is_none_or(|n| time > n) {
                newest = Some(time);
            }
        }
    }
    let age = newest.map_or(Duration::MAX, |n| now.duration_since(n).unwrap_or_default());
    (age >= min_age).then(|| Entry {
        path: path.to_path_buf(),
        size,
        newest,
    })
}

/// True when something near the top of `path` is a socket or a pipe: a running program
/// talks through it (an ssh agent, tmux, an input method), so the folder is in use.
/// Programs keep these close to the top, so the look stops a few levels down.
pub fn holds_live_endpoint(path: &Path) -> bool {
    walkdir::WalkDir::new(path)
        .max_depth(3)
        .follow_links(false)
        .follow_root_links(false)
        .into_iter()
        .flatten()
        .any(|e| e.metadata().is_ok_and(|m| is_live_endpoint(&m)))
}

/// When the file arrived where it is, which can be later than its change time: tar, unzip,
/// rsync, the Mac's Archive Utility and installers give the files they unpack their old
/// change time, folders included. On Windows the creation time is when they landed; on a
/// Mac or Linux the status change time is, which no program can set back.
#[cfg(unix)]
fn arrived(meta: &std::fs::Metadata) -> Option<SystemTime> {
    use std::os::unix::fs::MetadataExt;
    let secs = u64::try_from(meta.ctime()).ok()?;
    let nanos = u32::try_from(meta.ctime_nsec()).unwrap_or(0);
    SystemTime::UNIX_EPOCH.checked_add(Duration::new(secs, nanos))
}

#[cfg(not(unix))]
fn arrived(meta: &std::fs::Metadata) -> Option<SystemTime> {
    meta.created().ok()
}

#[cfg(unix)]
fn is_live_endpoint(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    let kind = meta.file_type();
    kind.is_socket() || kind.is_fifo() || kind.is_block_device() || kind.is_char_device()
}

#[cfg(not(unix))]
fn is_live_endpoint(_meta: &std::fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
fn is_mine(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no preconditions and cannot fail.
    let me = unsafe { libc::geteuid() };
    std::fs::symlink_metadata(path).is_ok_and(|m| m.uid() == me)
}

#[cfg(not(unix))]
fn is_mine(_path: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("allclean-sweep-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }

    const DAY: Duration = Duration::from_secs(86_400);

    #[test]
    fn only_entries_older_than_the_limit_are_offered() {
        let dir = sandbox("age");
        write(&dir.join("old.tmp"), 4096);
        write(&dir.join("folder/inner.bin"), 4096);
        write(&dir.join(".hidden"), 4096);
        let sweep = Sweep::new(24);

        // Everything was just written: nothing is a day old yet.
        assert!(entries(&dir, &sweep, SystemTime::now(), &|| false).is_empty());

        // Two days later, both visible entries are offered; hidden ones never.
        let later = SystemTime::now() + 2 * DAY;
        let mut found: Vec<_> = entries(&dir, &sweep, later, &|| false)
            .into_iter()
            .map(|e| fsutil::file_name(&e.path))
            .collect();
        found.sort();
        assert_eq!(found, ["folder", "old.tmp"]);

        // A folder with something new inside is as new as that.
        let fresh = sandbox("age-fresh");
        write(&fresh.join("job/a"), 10);
        assert_eq!(entries(&fresh, &Sweep::new(0), later, &|| false).len(), 1);
        assert!(entries(&fresh, &Sweep::new(24), SystemTime::now(), &|| false).is_empty());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&fresh);
    }

    /// tar, unzip and rsync keep the archive's dates: a folder unpacked a moment ago may say
    /// it changed a month ago. When it arrived is what counts.
    #[cfg(unix)]
    #[test]
    fn a_folder_just_unpacked_with_old_dates_is_new() {
        let dir = sandbox("unpacked");
        write(&dir.join("release/bin/tool"), 4096);
        let month_ago = SystemTime::now() - 30 * DAY;
        for path in ["release/bin/tool", "release/bin", "release"] {
            fs::File::open(dir.join(path))
                .unwrap()
                .set_modified(month_ago)
                .unwrap();
        }
        assert!(entries(&dir, &Sweep::new(24), SystemTime::now(), &|| false).is_empty());
        assert_eq!(
            entries(&dir, &Sweep::new(24), SystemTime::now() + 2 * DAY, &|| {
                false
            })
            .len(),
            1
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_with_another_disk_mounted_inside_is_left_alone() {
        let dir = sandbox("mounted");
        write(&dir.join("job/mnt/photo.jpg"), 10);
        write(&dir.join("plain.tmp"), 10);
        let later = SystemTime::now() + DAY;
        let found = fsutil::other_device::mounted_at(&dir.join("job/mnt"), || {
            entries(&dir, &Sweep::new(0), later, &|| false)
        });
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("plain.tmp"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_for_good_never_enters_another_disk() {
        let dir = sandbox("mounted-delete");
        write(&dir.join("job/mnt/photo.jpg"), 10);
        write(&dir.join("job/mnt/album/cover.jpg"), 10);
        // The order a folder lists its files in depends on the file system, so there are
        // enough neighbours for some to come after the mounted folder.
        let logs: Vec<PathBuf> = (0..32)
            .map(|i| dir.join(format!("job/log-{i}.txt")))
            .collect();
        logs.iter().for_each(|log| write(log, 10));
        let removed = fsutil::other_device::mounted_at(&dir.join("job/mnt"), || {
            remove_what_can_go(&dir.join("job"))
        });
        assert!(removed.is_err(), "the folder stays around the other disk");
        assert!(dir.join("job/mnt/photo.jpg").exists());
        assert!(dir.join("job/mnt/album/cover.jpg").exists());
        let left: Vec<_> = logs.iter().filter(|log| log.exists()).collect();
        assert!(left.is_empty(), "the rest still goes: {left:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn kept_names_are_never_offered() {
        let dir = sandbox("keep");
        write(&dir.join("Layout.ini"), 10);
        write(&dir.join("APP.EXE-1234.pf"), 10);
        let sweep = Sweep {
            keep: &["layout.ini"],
            ..Sweep::new(0)
        };
        let found = entries(&dir, &sweep, SystemTime::now() + DAY, &|| false);
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("APP.EXE-1234.pf"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_leaves_new_entries_and_counts_what_it_skips() {
        let dir = sandbox("clean");
        write(&dir.join("job/a"), 10);
        write(&dir.join("b.tmp"), 10);
        // Nothing is old enough yet: all skipped, nothing removed, no error.
        let outcome = clean(&dir, &Sweep::new(24), &|_| true, &remove_what_can_go);
        assert_eq!((outcome.removed, outcome.skipped), (0, 2));
        assert!(dir.join("b.tmp").exists());

        // With no age limit, the guard still has the last word.
        let outcome = clean(
            &dir,
            &Sweep::new(0),
            &|p| !p.ends_with("job"),
            &remove_what_can_go,
        );
        assert_eq!((outcome.removed, outcome.skipped), (1, 1));
        assert!(dir.join("job/a").exists() && !dir.join("b.tmp").exists());
        // The folder itself always stays.
        assert!(dir.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_removal_is_a_skip_not_an_error() {
        let dir = sandbox("fail");
        write(&dir.join("locked.tmp"), 10);
        let refuse = |_: &Path| Err(io::Error::from(io::ErrorKind::PermissionDenied));
        let outcome = clean(&dir, &Sweep::new(0), &|_| true, &refuse);
        assert_eq!((outcome.removed, outcome.skipped), (0, 1));
        assert!(
            outcome.kept_bytes > 0,
            "what stayed is not counted as freed"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// A folder the system won't let us empty: what can go goes, the rest is skipped.
    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_skipped_quietly() {
        use std::os::unix::fs::PermissionsExt;
        let dir = sandbox("readonly");
        write(&dir.join("free.tmp"), 10);
        write(&dir.join("stuck/inner.tmp"), 10);
        fs::set_permissions(dir.join("stuck"), fs::Permissions::from_mode(0o555)).unwrap();
        // Root may delete anything; the test only means something for a normal user.
        let root = unsafe { libc::geteuid() } == 0;
        let outcome = clean(&dir, &Sweep::new(0), &|_| true, &remove_what_can_go);
        let _ = fs::set_permissions(dir.join("stuck"), fs::Permissions::from_mode(0o755));
        assert!(!dir.join("free.tmp").exists());
        if !root {
            assert_eq!((outcome.removed, outcome.skipped), (1, 1));
            assert!(dir.join("stuck/inner.tmp").exists());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn folders_with_a_socket_inside_are_left_alone() {
        let dir = sandbox("socket");
        fs::create_dir_all(dir.join("ssh-agent")).unwrap();
        let _listener = std::os::unix::net::UnixListener::bind(dir.join("ssh-agent/agent.1"));
        write(&dir.join("plain.tmp"), 10);
        let found = entries(&dir, &Sweep::new(0), SystemTime::now() + DAY, &|| false);
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("plain.tmp"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn remove_what_can_go_never_follows_links() {
        let dir = sandbox("links");
        let outside = sandbox("links-outside");
        write(&outside.join("keep.txt"), 10);
        fs::create_dir_all(dir.join("job")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, dir.join("job/link")).unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("top-link")).unwrap();
            remove_what_can_go(&dir.join("top-link")).unwrap();
            assert!(!fsutil::exists(&dir.join("top-link")));
        }
        remove_what_can_go(&dir.join("job")).unwrap();
        assert!(!dir.join("job").exists());
        assert!(outside.join("keep.txt").exists());
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&outside);
    }
}
