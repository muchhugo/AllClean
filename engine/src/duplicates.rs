//! Finds files with exactly the same contents. Only reads.
//!
//! Files are grouped by size, then by their first and last 64 KiB, and only then
//! compared byte by byte, so two files are called copies only when every byte
//! matches. The same folders the big-files list skips are skipped here, links are
//! not followed, and two names of one file (a hard link) don't count: deleting one
//! frees nothing. Neither do copies that APFS cloned (Finder's Duplicate makes them):
//! they share their blocks on disk, so they are left out of the groups and counted apart.
//! Files on the "never delete" list are left out.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crate::file_id;
use crate::fsutil;
use crate::guard::Guard;
use crate::large_files;
use crate::model::{DuplicateFile, DuplicateGroup, DuplicatesRequest, DuplicatesResult};
use crate::options::Exclusions;
use crate::scan_root::{self, ScanRoot};

/// Bytes read from each end of a file before comparing it whole.
const END_BYTES: usize = 64 * 1024;
const CHUNK: usize = 64 * 1024;
const MAX_GROUPS: usize = 2000;
const MAX_FILES_PER_GROUP: usize = 500;
const PROGRESS_EVERY: Duration = Duration::from_millis(80);

#[derive(Clone, Debug)]
struct Candidate {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

/// Finds identical files under the requested root. See [`find_duplicates_cancellable`].
pub fn find_duplicates(
    request: &DuplicatesRequest,
    progress: &mut dyn FnMut(&str),
) -> DuplicatesResult {
    find_duplicates_cancellable(request, progress, &AtomicBool::new(false))
}

/// Same as [`find_duplicates`], but stops soon after `cancel` becomes true. A stopped
/// search returns no groups and `cancelled: true`. A root that is neither the home folder
/// nor a mounted non-system disk returns no groups either.
pub fn find_duplicates_cancellable(
    request: &DuplicatesRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> DuplicatesResult {
    let home = request
        .home
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(fsutil::home);
    match scan_root::resolve(request.root.as_deref(), &home) {
        Some(root) => find_in(request, &root, &home, progress, cancel),
        None => DuplicatesResult::default(),
    }
}

/// Identical files under `root`, which the caller already checked.
pub(crate) fn find_in(
    request: &DuplicatesRequest,
    root: &ScanRoot,
    home: &Path,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> DuplicatesResult {
    let mut finder = Finder {
        home,
        progress,
        last_report: Instant::now(),
        cancel,
    };
    let exclusions = Exclusions::new(&request.rules, home);
    let candidates = finder.collect(root, &exclusions, request.min_size_bytes.max(1));
    let mut sets = Vec::new();
    for same_size in group_by_size(candidates) {
        for same_ends in finder.split_by_ends(same_size) {
            sets.extend(finder.split_by_content(same_ends));
        }
    }
    if finder.cancelled() {
        return DuplicatesResult {
            cancelled: true,
            ..DuplicatesResult::default()
        };
    }
    let (sets, cloned_bytes) = drop_clones(sets, &file_id::clone_key);
    let guard = root.guard(&request.rules, home, request.temp_dir.as_deref());
    DuplicatesResult {
        cloned_bytes,
        ..summarize(sets, &guard, request.limit)
    }
}

/// Keeps one file of each set of pure clones, the oldest, and drops sets left with one file.
/// Returns the sets and the bytes of the clones left out. `clone_key` tells which files
/// share their data on disk; `None` means a file shares it with no one.
fn drop_clones(
    sets: Vec<Vec<Candidate>>,
    clone_key: &dyn Fn(&Path) -> Option<(u64, u64)>,
) -> (Vec<Vec<Candidate>>, u64) {
    let mut cloned = 0u64;
    let mut kept_sets = Vec::with_capacity(sets.len());
    for mut set in sets {
        set.sort_by(|a, b| {
            (a.modified.is_none(), a.modified, &a.path).cmp(&(
                b.modified.is_none(),
                b.modified,
                &b.path,
            ))
        });
        let mut seen = HashSet::new();
        set.retain(|file| {
            let first = clone_key(&file.path).is_none_or(|key| seen.insert(key));
            if !first {
                cloned = cloned.saturating_add(file.size);
            }
            first
        });
        if set.len() > 1 {
            kept_sets.push(set);
        }
    }
    (kept_sets, cloned)
}

struct Finder<'a> {
    home: &'a Path,
    progress: &'a mut dyn FnMut(&str),
    last_report: Instant,
    cancel: &'a AtomicBool,
}

impl Finder<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn report(&mut self, path: &Path) {
        if self.last_report.elapsed() >= PROGRESS_EVERY {
            (self.progress)(&fsutil::tilde(path, self.home));
            self.last_report = Instant::now();
        }
    }

    /// Every file worth comparing: big enough, not on the "never delete" list, and each
    /// file once even when it has several names.
    fn collect(
        &mut self,
        root: &ScanRoot,
        exclusions: &Exclusions,
        min_size: u64,
    ) -> Vec<Candidate> {
        let mut seen_links = HashSet::new();
        let mut found = Vec::new();
        for entry in large_files::walk(root) {
            if self.cancelled() {
                break;
            }
            self.report(entry.path());
            if !entry.file_type().is_file() {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            // A name that isn't valid Unicode can't be named back to the engine to move.
            if meta.len() < min_size
                || exclusions.is_excluded(entry.path())
                || fsutil::utf8_path(entry.path()).is_none()
            {
                continue;
            }
            if file_id::hard_link_key(&meta).is_some_and(|key| !seen_links.insert(key)) {
                continue;
            }
            found.push(Candidate {
                path: entry.into_path(),
                size: meta.len(),
                modified: meta.modified().ok(),
            });
        }
        found
    }

    /// Splits files of one size by a fingerprint of their first and last bytes.
    /// Files that can't be read are dropped.
    fn split_by_ends(&mut self, files: Vec<Candidate>) -> Vec<Vec<Candidate>> {
        let mut buckets: HashMap<u64, Vec<Candidate>> = HashMap::new();
        for file in files {
            if self.cancelled() {
                break;
            }
            self.report(&file.path);
            if let Ok(key) = ends_fingerprint(&file.path, file.size) {
                buckets.entry(key).or_default().push(file);
            }
        }
        buckets.into_values().filter(|b| b.len() > 1).collect()
    }

    /// Splits files that look alike into sets whose every byte matches.
    fn split_by_content(&mut self, mut remaining: Vec<Candidate>) -> Vec<Vec<Candidate>> {
        let mut sets = Vec::new();
        while remaining.len() > 1 && !self.cancelled() {
            let first = remaining.swap_remove(0);
            self.report(&first.path);
            let cancel = self.cancel;
            let stop = || cancel.load(Ordering::Relaxed);
            let (same, rest): (Vec<_>, Vec<_>) = remaining
                .into_iter()
                .partition(|other| same_content(&first.path, &other.path, &stop).unwrap_or(false));
            if !same.is_empty() {
                let mut set = vec![first];
                set.extend(same);
                sets.push(set);
            }
            remaining = rest;
        }
        sets
    }
}

/// Files by size, only sizes shared by two or more, biggest first.
fn group_by_size(files: Vec<Candidate>) -> Vec<Vec<Candidate>> {
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    for file in files {
        by_size.entry(file.size).or_default().push(file);
    }
    let mut groups: Vec<Vec<Candidate>> = by_size.into_values().filter(|g| g.len() > 1).collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g[0].size));
    groups
}

/// A fingerprint of the first and last [`END_BYTES`] of a file. Two files with different
/// fingerprints differ; equal ones are still compared in full.
fn ends_fingerprint(path: &Path, size: u64) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut hasher = DefaultHasher::new();
    let mut buffer = vec![0u8; END_BYTES];
    let head = read_up_to(&mut file, &mut buffer)?;
    hasher.write(&buffer[..head]);
    let tail_start = size.saturating_sub(END_BYTES as u64).max(head as u64);
    if tail_start < size {
        file.seek(SeekFrom::Start(tail_start))?;
        let tail = read_up_to(&mut file, &mut buffer)?;
        hasher.write(&buffer[..tail]);
    }
    Ok(hasher.finish())
}

/// True when both files hold exactly the same bytes. Gives up (false) when `stop` says so.
fn same_content(a: &Path, b: &Path, stop: &dyn Fn() -> bool) -> io::Result<bool> {
    let (mut left, mut right) = (File::open(a)?, File::open(b)?);
    let (mut lbuf, mut rbuf) = (vec![0u8; CHUNK], vec![0u8; CHUNK]);
    loop {
        if stop() {
            return Ok(false);
        }
        let l = read_up_to(&mut left, &mut lbuf)?;
        let r = read_up_to(&mut right, &mut rbuf)?;
        if l != r || lbuf[..l] != rbuf[..r] {
            return Ok(false);
        }
        if l == 0 {
            return Ok(true);
        }
    }
}

/// Fills `buffer` as far as the file allows; returns how many bytes were read.
fn read_up_to(file: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(filled)
}

/// Turns the sets into groups, the ones that waste most first.
fn summarize(sets: Vec<Vec<Candidate>>, guard: &Guard, limit: usize) -> DuplicatesResult {
    let mut groups: Vec<DuplicateGroup> = sets
        .into_iter()
        .filter_map(|s| to_group(s, guard))
        .collect();
    groups.sort_by(|a, b| {
        b.wasted
            .cmp(&a.wasted)
            .then_with(|| a.files[0].path.cmp(&b.files[0].path))
    });
    let wasted_bytes = groups
        .iter()
        .map(|g| g.wasted)
        .fold(0u64, u64::saturating_add);
    let limit = limit.clamp(1, MAX_GROUPS);
    let truncated = groups.len() > limit;
    groups.truncate(limit);
    DuplicatesResult {
        groups,
        wasted_bytes,
        truncated,
        ..DuplicatesResult::default()
    }
}

/// One group, with the copy to keep marked and listed first. A group where no copy may
/// be moved frees nothing, so it is left out.
fn to_group(set: Vec<Candidate>, guard: &Guard) -> Option<DuplicateGroup> {
    let size = set.first()?.size;
    let mut files: Vec<(DuplicateFile, Option<SystemTime>)> = set
        .into_iter()
        .map(|c| {
            let file = DuplicateFile {
                path: c.path.to_string_lossy().into_owned(),
                name: fsutil::file_name(&c.path),
                modified: fsutil::unix_seconds(c.modified),
                protected: !guard.allows(&c.path),
                keep: false,
            };
            (file, c.modified)
        })
        .collect();
    if files.iter().all(|(f, _)| f.protected) {
        return None;
    }
    files.sort_by_cached_key(|(file, modified)| keep_order(file, *modified));
    files[0].0.keep = true;
    let copies = files.len() as u64;
    let mut files: Vec<DuplicateFile> = files.into_iter().map(|(f, _)| f).collect();
    files.truncate(MAX_FILES_PER_GROUP);
    Some(DuplicateGroup {
        size,
        wasted: size.saturating_mul(copies - 1),
        files,
    })
}

/// Sorts the best copy to keep first: one that may not be moved anyway, then one outside
/// Downloads, then the oldest, then the shortest path.
fn keep_order(
    file: &DuplicateFile,
    modified: Option<SystemTime>,
) -> (bool, bool, bool, Option<SystemTime>, usize, String) {
    let in_downloads = Path::new(&file.path).components().any(|c| {
        c.as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case("Downloads")
    });
    (
        !file.protected,
        in_downloads,
        modified.is_none(),
        modified,
        file.path.len(),
        file.path.clone(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rule, RuleKind};
    use crate::scan_root::RootKind;
    use std::fs;

    struct Sandbox {
        base: PathBuf,
    }

    impl Sandbox {
        fn new(name: &str) -> Sandbox {
            let base = fsutil::real_path(&std::env::temp_dir())
                .join(format!("allclean-dups-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            Sandbox { base }
        }

        fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
            let path = self.base.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }

        fn age(&self, rel: &str, days: u64) {
            let when = SystemTime::now() - Duration::from_secs(days * 86_400);
            let file = File::options()
                .write(true)
                .open(self.base.join(rel))
                .unwrap();
            file.set_modified(when).unwrap();
        }

        fn request(&self) -> DuplicatesRequest {
            DuplicatesRequest {
                min_size_bytes: 1,
                home: Some(self.base.join("home").to_string_lossy().into_owned()),
                temp_dir: Some(self.base.join("tmp").to_string_lossy().into_owned()),
                ..DuplicatesRequest::default()
            }
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn content(len: usize, seed: u8) -> Vec<u8> {
        (0..len)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    fn names(group: &DuplicateGroup) -> Vec<&str> {
        group.files.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn finds_true_copies_and_keeps_the_one_outside_downloads() {
        let s = Sandbox::new("basic");
        let video = content(300_000, 1);
        s.write("home/Downloads/video.mp4", &video);
        s.write("home/Movies/video.mp4", &video);
        s.write("home/Backup/video-copy.mp4", &video);
        s.age("home/Backup/video-copy.mp4", 30);
        s.write("home/Movies/other.mp4", &content(300_000, 2));
        let doc = content(5_000, 9);
        s.write("home/a/doc.pdf", &doc);
        s.write("home/b/doc.pdf", &doc);

        let result = find_duplicates(&s.request(), &mut |_| {});
        assert_eq!(result.groups.len(), 2);
        let videos = &result.groups[0];
        assert_eq!(videos.size, 300_000);
        assert_eq!(videos.wasted, 600_000);
        assert_eq!(videos.files.len(), 3);
        assert_eq!(
            names(videos)[0],
            "video-copy.mp4",
            "the oldest outside Downloads"
        );
        assert!(videos.files[0].keep);
        assert_eq!(videos.files.iter().filter(|f| f.keep).count(), 1);
        assert_eq!(result.wasted_bytes, 600_000 + 5_000);
        assert!(!result.truncated && !result.cancelled);
    }

    #[test]
    fn clones_share_their_blocks_so_they_are_counted_apart() {
        let file = |path: &str, days: u64| Candidate {
            path: PathBuf::from(path),
            size: 100,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(days * 86_400)),
        };
        // "photo copy" is Finder's clone of "photo"; "backup" is a real second copy.
        // "a" and "b" are clones of each other with no other copy: nothing to free.
        let sets = vec![
            vec![
                file("/h/photo copy", 9),
                file("/h/photo", 1),
                file("/h/backup", 5),
            ],
            vec![file("/h/a", 1), file("/h/b", 2)],
        ];
        let key = |p: &Path| match p.to_str()? {
            "/h/photo" | "/h/photo copy" => Some((1, 7)),
            "/h/a" | "/h/b" => Some((1, 8)),
            _ => None,
        };
        let (sets, cloned) = drop_clones(sets, &key);
        assert_eq!(cloned, 200);
        assert_eq!(sets.len(), 1);
        let paths: Vec<&Path> = sets[0].iter().map(|c| c.path.as_path()).collect();
        assert_eq!(paths, [Path::new("/h/photo"), Path::new("/h/backup")]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn names_that_are_not_text_are_left_out() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let s = Sandbox::new("utf8");
        let data = content(20_000, 5);
        s.write("home/a/photo.jpg", &data);
        s.write("home/b/photo.jpg", &data);
        let odd = s
            .base
            .join("home/c")
            .join(OsStr::from_bytes(b"photo-\xff.jpg"));
        fs::create_dir_all(odd.parent().unwrap()).unwrap();
        fs::write(&odd, &data).unwrap();
        let result = find_duplicates(&s.request(), &mut |_| {});
        assert_eq!(result.groups.len(), 1);
        assert_eq!(names(&result.groups[0]), ["photo.jpg", "photo.jpg"]);
        assert_eq!(result.wasted_bytes, 20_000);
    }

    #[test]
    fn same_ends_but_different_middle_are_not_copies() {
        let s = Sandbox::new("middle");
        let mut a = content(400_000, 3);
        s.write("home/x/a.bin", &a);
        a[200_000] ^= 0xFF;
        s.write("home/y/b.bin", &a);
        let result = find_duplicates(&s.request(), &mut |_| {});
        assert!(result.groups.is_empty());
    }

    #[test]
    fn skips_small_files_skipped_folders_and_never_delete() {
        let s = Sandbox::new("skips");
        let data = content(50_000, 4);
        for rel in [
            "home/Library/Caches/a.bin",
            "home/.git/objects/a.bin",
            "home/dev/node_modules/a.bin",
            "home/Photos.photoslibrary/a.bin",
            "home/Keep/a.bin",
            "home/Work/a.bin",
        ] {
            s.write(rel, &data);
        }
        let mut request = s.request();
        request.rules = vec![Rule {
            kind: RuleKind::Path,
            value: "~/Keep".into(),
            note: String::new(),
        }];
        assert!(find_duplicates(&request, &mut |_| {}).groups.is_empty());

        s.write("home/Other/a.bin", &data);
        assert_eq!(find_duplicates(&request, &mut |_| {}).groups.len(), 1);
        request.min_size_bytes = 60_000;
        assert!(find_duplicates(&request, &mut |_| {}).groups.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn links_and_hard_links_are_not_copies() {
        use std::os::unix::fs::symlink;
        let s = Sandbox::new("links");
        let original = s.write("home/data/a.bin", &content(80_000, 5));
        fs::hard_link(&original, s.base.join("home/data/b.bin")).unwrap();
        symlink(&original, s.base.join("home/data/c.bin")).unwrap();
        let outside = s.write("outside/a.bin", &content(80_000, 5));
        symlink(outside.parent().unwrap(), s.base.join("home/escape")).unwrap();
        let result = find_duplicates(&s.request(), &mut |_| {});
        assert!(result.groups.is_empty(), "{:?}", result.groups);
    }

    #[test]
    fn limits_groups_but_counts_all_waste() {
        let s = Sandbox::new("limit");
        for i in 0..3u8 {
            let data = content(10_000 + usize::from(i) * 1000, i);
            s.write(&format!("home/a/{i}.bin"), &data);
            s.write(&format!("home/b/{i}.bin"), &data);
        }
        let mut request = s.request();
        request.limit = 2;
        let result = find_duplicates(&request, &mut |_| {});
        assert_eq!(result.groups.len(), 2);
        assert!(result.truncated);
        assert_eq!(result.wasted_bytes, 10_000 + 11_000 + 12_000);
        assert_eq!(result.groups[0].size, 12_000);
    }

    #[test]
    fn refuses_other_roots_and_stops_when_cancelled() {
        let s = Sandbox::new("refuse");
        let data = content(20_000, 6);
        s.write("home/a/x.bin", &data);
        s.write("home/b/x.bin", &data);
        let mut request = s.request();
        request.root = Some(s.base.join("home/a").to_string_lossy().into_owned());
        assert!(find_duplicates(&request, &mut |_| {}).groups.is_empty());

        let stopped =
            find_duplicates_cancellable(&s.request(), &mut |_| {}, &AtomicBool::new(true));
        assert!(stopped.cancelled && stopped.groups.is_empty());
    }

    #[test]
    fn works_on_a_disk_root_and_skips_its_system_folders() {
        let s = Sandbox::new("volume");
        let data = content(20_000, 7);
        s.write("disk/Backups/1/x.bin", &data);
        s.write("disk/Backups/2/x.bin", &data);
        s.write("disk/$RECYCLE.BIN/x.bin", &data);
        let root = ScanRoot {
            path: s.base.join("disk"),
            kind: RootKind::Volume,
        };
        let home = s.base.join("home");
        let result = find_in(
            &s.request(),
            &root,
            &home,
            &mut |_| {},
            &AtomicBool::new(false),
        );
        assert_eq!(result.groups.len(), 1);
        assert_eq!(result.groups[0].files.len(), 2);
        assert!(result.groups[0].files.iter().all(|f| !f.protected));
    }

    #[test]
    fn compares_files_of_every_length_exactly() {
        let s = Sandbox::new("lengths");
        for len in [
            1usize,
            END_BYTES - 1,
            END_BYTES,
            END_BYTES + 1,
            2 * END_BYTES + 7,
        ] {
            let a = s.write(&format!("a-{len}"), &content(len, 8));
            let b = s.write(&format!("b-{len}"), &content(len, 8));
            let mut changed = content(len, 8);
            changed[len - 1] ^= 1;
            let c = s.write(&format!("c-{len}"), &changed);
            let never = || false;
            assert!(same_content(&a, &b, &never).unwrap(), "{len}");
            assert!(!same_content(&a, &c, &never).unwrap(), "{len}");
            let size = len as u64;
            assert_eq!(
                ends_fingerprint(&a, size).unwrap(),
                ends_fingerprint(&b, size).unwrap()
            );
            assert_ne!(
                ends_fingerprint(&a, size).unwrap(),
                ends_fingerprint(&c, size).unwrap()
            );
        }
    }

    #[test]
    fn keeps_a_copy_that_may_not_move_and_drops_groups_that_free_nothing() {
        let s = Sandbox::new("protected");
        let data = content(30_000, 10);
        s.write("home/OneDrive/report.pdf", &data);
        s.write("home/Desktop/report.pdf", &data);
        s.write("home/OneDrive/a/only.bin", &content(30_000, 11));
        s.write("home/OneDrive/b/only.bin", &content(30_000, 11));
        let result = find_duplicates(&s.request(), &mut |_| {});
        assert_eq!(result.groups.len(), 1);
        let files = &result.groups[0].files;
        assert!(files[0].protected && files[0].keep);
        assert!(files[0].path.contains("OneDrive"));
        assert!(!files[1].protected && !files[1].keep);
        assert_eq!(result.wasted_bytes, 30_000);
    }
}
