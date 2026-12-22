//! A map of where the space goes under one folder, like a space lens: a tree of
//! folders and files, biggest first, a few levels deep. Only reads.
//!
//! Links are never followed and the walk never crosses into another mounted disk,
//! so the sizes are what this folder itself holds. Folders that can't be read are
//! left out quietly and counted.

use std::collections::HashSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::file_id;
use crate::fsutil;
use crate::guard::Guard;
use crate::l10n::Lang;
use crate::model::{DiskMapRequest, DiskMapResult, DiskNode};
use crate::scan_root::{self, ScanRoot};

/// Children shown per folder; the rest are folded into one "other" node.
const MAX_CHILDREN: usize = 24;
const MAX_DEPTH: u32 = 6;
const MAX_SHARE: f64 = 0.5;
/// Folders built as nodes at most. Past this, deeper folders are only measured.
const MAX_BUILT_NODES: usize = 50_000;
const PROGRESS_EVERY: Duration = Duration::from_millis(80);
const CANCEL_CHECK_EVERY: usize = 512;

/// Maps the space under the requested root. See [`disk_map_cancellable`].
pub fn disk_map(request: &DiskMapRequest, progress: &mut dyn FnMut(&str)) -> DiskMapResult {
    disk_map_cancellable(request, progress, &AtomicBool::new(false))
}

/// Same as [`disk_map`], but stops soon after `cancel` becomes true. A stopped map
/// returns no tree and `cancelled: true`. A root that is neither the home folder nor
/// a mounted non-system disk returns no tree either.
pub fn disk_map_cancellable(
    request: &DiskMapRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> DiskMapResult {
    let home = request
        .home
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(fsutil::home);
    match scan_root::resolve(request.root.as_deref(), &home) {
        Some(root) => map_root(request, &root, &home, progress, cancel),
        None => DiskMapResult::default(),
    }
}

/// Maps `root`, which the caller already checked.
pub(crate) fn map_root(
    request: &DiskMapRequest,
    root: &ScanRoot,
    home: &Path,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> DiskMapResult {
    let Ok(root_meta) = fs::symlink_metadata(&root.path) else {
        return DiskMapResult::default();
    };
    if !root_meta.is_dir() {
        return DiskMapResult::default();
    }
    let mut mapper = Mapper {
        guard: root.guard(&request.rules, home, request.temp_dir.as_deref()),
        home,
        lang: request.lang,
        max_depth: request.max_depth.clamp(1, MAX_DEPTH),
        min_share: sane_share(request.min_share),
        root_device: file_id::device(&root_meta),
        seen_links: HashSet::new(),
        skipped: 0,
        built: 0,
        progress,
        last_report: Instant::now(),
        cancel,
    };
    let mut tree = mapper.folder(&root.path, 0);
    if mapper.cancelled() {
        return DiskMapResult {
            cancelled: true,
            ..DiskMapResult::default()
        };
    }
    tree.name = root_name(&root.path);
    tree.protected = !mapper.guard.allows(&root.path);
    DiskMapResult {
        root: Some(tree),
        skipped_folders: mapper.skipped,
        cancelled: false,
    }
}

fn sane_share(share: f64) -> f64 {
    if share.is_finite() {
        share.clamp(0.0, MAX_SHARE)
    } else {
        0.0
    }
}

fn root_name(path: &Path) -> String {
    let name = fsutil::file_name(path);
    if name.is_empty() {
        path.to_string_lossy().into_owned()
    } else {
        name
    }
}

struct Mapper<'a> {
    guard: Guard,
    home: &'a Path,
    lang: Lang,
    max_depth: u32,
    min_share: f64,
    root_device: Option<u64>,
    /// Files with more than one name, so their data is counted once.
    seen_links: HashSet<(u64, u64)>,
    skipped: u64,
    built: usize,
    progress: &'a mut dyn FnMut(&str),
    last_report: Instant,
    cancel: &'a AtomicBool,
}

impl Mapper<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn report(&mut self, path: &Path) {
        if self.last_report.elapsed() >= PROGRESS_EVERY {
            (self.progress)(&fsutil::tilde(path, self.home));
            self.last_report = Instant::now();
        }
    }

    /// A folder at `depth` with its children as nodes, biggest first.
    fn folder(&mut self, path: &Path, depth: u32) -> DiskNode {
        self.built += 1;
        self.report(path);
        let Ok(entries) = fs::read_dir(path) else {
            self.skipped += 1;
            return node(path, 0, true, Vec::new());
        };
        let mut children = Vec::new();
        for entry in entries.flatten() {
            if self.cancelled() {
                break;
            }
            let child = entry.path();
            let Ok(meta) = fs::symlink_metadata(&child) else {
                continue;
            };
            if let Some(n) = self.child_node(&child, &meta, depth + 1) {
                children.push(n);
            }
        }
        let size = children.iter().map(|c| c.size).sum();
        let children = self.fold(children, size);
        node(path, size, true, children)
    }

    /// A child entry, or `None` for links, other mounted disks and special files.
    fn child_node(&mut self, path: &Path, meta: &Metadata, depth: u32) -> Option<DiskNode> {
        if meta.is_file() {
            return Some(node(path, self.file_size(meta), false, Vec::new()));
        }
        if !meta.is_dir() || !self.same_disk(meta) {
            return None;
        }
        if depth < self.max_depth && self.built < MAX_BUILT_NODES {
            Some(self.folder(path, depth))
        } else {
            Some(node(path, self.measure(path), true, Vec::new()))
        }
    }

    fn same_disk(&self, meta: &Metadata) -> bool {
        match (self.root_device, file_id::device(meta)) {
            (Some(root), Some(here)) => root == here,
            _ => true,
        }
    }

    /// Bytes on disk, or 0 for another name of a file already counted.
    fn file_size(&mut self, meta: &Metadata) -> u64 {
        match file_id::hard_link_key(meta) {
            Some(key) if !self.seen_links.insert(key) => 0,
            _ => fsutil::allocated(meta),
        }
    }

    /// Everything under a folder that is too deep to show, without building nodes.
    fn measure(&mut self, path: &Path) -> u64 {
        let mut total = 0u64;
        let walker = walkdir::WalkDir::new(path)
            .min_depth(1)
            .follow_links(false)
            .same_file_system(true);
        for (index, entry) in walker.into_iter().enumerate() {
            if index % CANCEL_CHECK_EVERY == 0 && self.cancelled() {
                break;
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    self.skipped += 1;
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }
            self.report(entry.path());
            if let Ok(meta) = entry.metadata() {
                total = total.saturating_add(self.file_size(&meta));
            }
        }
        total
    }

    /// Keeps the biggest children that are at least `min_share` of the parent, at most
    /// [`MAX_CHILDREN`], marks them, and folds the rest into one "other" node.
    fn fold(&self, mut children: Vec<DiskNode>, parent_size: u64) -> Vec<DiskNode> {
        children.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        let threshold = (parent_size as f64 * self.min_share) as u64;
        let keep = children
            .iter()
            .take(MAX_CHILDREN)
            .take_while(|c| c.size >= threshold)
            .count();
        let rest = children.split_off(keep);
        for child in &mut children {
            child.protected |= !self.guard.allows(Path::new(&child.path));
        }
        if !rest.is_empty() {
            children.push(self.other(&rest));
        }
        children
    }

    fn other(&self, folded: &[DiskNode]) -> DiskNode {
        DiskNode {
            name: self.lang.tr("Outros", "Other", "Otros").to_string(),
            path: String::new(),
            size: folded.iter().map(|c| c.size).sum(),
            is_dir: false,
            protected: true,
            children: Vec::new(),
            other_count: Some(folded.len() as u64),
        }
    }
}

/// A name that isn't valid Unicode still counts in the map, but can't be chosen: its text
/// would name a file that doesn't exist.
fn node(path: &Path, size: u64, is_dir: bool, children: Vec<DiskNode>) -> DiskNode {
    let text = fsutil::utf8_path(path);
    DiskNode {
        name: fsutil::file_name(path),
        protected: text.is_none(),
        path: text.unwrap_or_else(|| path.to_string_lossy().into_owned()),
        size,
        is_dir,
        children,
        other_count: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rule, RuleKind};
    use crate::scan_root::RootKind;

    struct Sandbox {
        base: PathBuf,
    }

    impl Sandbox {
        fn new(name: &str) -> Sandbox {
            let base = fsutil::real_path(&std::env::temp_dir())
                .join(format!("allclean-map-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&base);
            fs::create_dir_all(&base).unwrap();
            Sandbox { base }
        }

        fn write(&self, rel: &str, bytes: usize) -> PathBuf {
            let path = self.base.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![3u8; bytes]).unwrap();
            path
        }

        fn request(&self) -> DiskMapRequest {
            DiskMapRequest {
                home: Some(self.base.join("home").to_string_lossy().into_owned()),
                temp_dir: Some(self.base.join("tmp").to_string_lossy().into_owned()),
                ..DiskMapRequest::default()
            }
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn map(request: &DiskMapRequest) -> DiskMapResult {
        disk_map(request, &mut |_| {})
    }

    fn child<'a>(node: &'a DiskNode, name: &str) -> &'a DiskNode {
        node.children
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no child {name} in {}", node.name))
    }

    #[test]
    fn sizes_add_up_biggest_first_and_stop_at_the_depth() {
        let s = Sandbox::new("depth");
        s.write("home/Videos/a/b/c/deep.mkv", 400_000);
        s.write("home/Videos/clip.mp4", 200_000);
        s.write("home/Downloads/setup.zip", 300_000);
        let mut request = s.request();
        request.max_depth = 2;
        let tree = map(&request).root.unwrap();

        assert_eq!(tree.name, "home");
        assert!(tree.protected, "the home folder itself never moves");
        assert_eq!(tree.children[0].name, "Videos");
        assert_eq!(tree.children[1].name, "Downloads");
        assert_eq!(tree.size, tree.children.iter().map(|c| c.size).sum::<u64>());
        let videos = child(&tree, "Videos");
        assert!(videos.protected, "a kept home folder");
        let a = child(videos, "a");
        assert!(
            a.is_dir && a.children.is_empty(),
            "depth 2 is measured, not opened"
        );
        assert!(a.size >= 400_000);
        assert!(!a.protected);
        assert!(!child(videos, "clip.mp4").is_dir);
    }

    #[test]
    fn folds_small_and_extra_children_into_other() {
        let s = Sandbox::new("fold");
        s.write("home/big.bin", 2_000_000);
        for i in 0..30 {
            s.write(&format!("home/small-{i:02}.txt"), 100);
        }
        let mut request = s.request();
        request.lang = Lang::Pt;
        request.min_share = 0.01;
        let tree = map(&request).root.unwrap();
        assert_eq!(tree.children.len(), 2);
        assert_eq!(tree.children[0].name, "big.bin");
        let other = &tree.children[1];
        assert_eq!(other.name, "Outros");
        assert_eq!(other.other_count, Some(30));
        assert!(other.path.is_empty() && other.protected);

        // With no share limit, the count limit still holds.
        request.min_share = 0.0;
        let tree = map(&request).root.unwrap();
        assert_eq!(tree.children.len(), MAX_CHILDREN + 1);
        assert_eq!(tree.children[MAX_CHILDREN].other_count, Some(7));
    }

    #[test]
    fn marks_never_delete_folders_as_protected() {
        let s = Sandbox::new("rules");
        s.write("home/Projects/keep/a.bin", 100_000);
        s.write("home/Projects/old/b.bin", 100_000);
        let mut request = s.request();
        request.rules = vec![Rule {
            kind: RuleKind::Path,
            value: "~/Projects/keep".into(),
            note: String::new(),
        }];
        let tree = map(&request).root.unwrap();
        let projects = child(&tree, "Projects");
        assert!(child(projects, "keep").protected);
        assert!(!child(projects, "old").protected);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn names_that_are_not_text_count_but_cannot_be_chosen() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let s = Sandbox::new("utf8");
        let odd = s
            .base
            .join("home/Projects")
            .join(OsStr::from_bytes(b"old-\xff"));
        fs::create_dir_all(&odd).unwrap();
        fs::write(odd.join("a.bin"), vec![3u8; 100_000]).unwrap();
        s.write("home/Projects/new/b.bin", 100_000);
        let tree = map(&s.request()).root.unwrap();
        let projects = child(&tree, "Projects");
        let node = child(projects, "old-\u{FFFD}");
        assert!(node.protected);
        assert!(node.size >= 100_000);
        assert!(!child(projects, "new").protected);
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_links_and_counts_hard_links_once() {
        use std::os::unix::fs::symlink;
        let s = Sandbox::new("links");
        let outside = s.write("outside/huge.bin", 3_000_000);
        let inside = s.write("home/data/file.bin", 500_000);
        fs::hard_link(&inside, s.base.join("home/data/same.bin")).unwrap();
        symlink(outside.parent().unwrap(), s.base.join("home/escape")).unwrap();
        symlink(&outside, s.base.join("home/huge-link")).unwrap();
        let tree = map(&s.request()).root.unwrap();
        assert!(tree.children.iter().all(|c| c.name != "escape"));
        assert!(tree.children.iter().all(|c| c.name != "huge-link"));
        let data = child(&tree, "data");
        assert!(data.size < 1_000_000, "the hard link is counted once");
    }

    #[cfg(unix)]
    #[test]
    fn counts_folders_it_cannot_read() {
        use std::os::unix::fs::PermissionsExt;
        let s = Sandbox::new("unreadable");
        s.write("home/locked/secret.bin", 1000);
        let locked = s.base.join("home/locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let readable = fs::read_dir(&locked).is_ok(); // root can still read it
        let result = map(&s.request());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.root.is_some());
        if !readable {
            assert_eq!(result.skipped_folders, 1);
        }
    }

    #[test]
    fn refuses_other_roots_and_stops_when_cancelled() {
        let s = Sandbox::new("refuse");
        s.write("home/a.bin", 1000);
        let mut request = s.request();
        request.root = Some(s.base.join("outside").to_string_lossy().into_owned());
        assert!(map(&request).root.is_none());
        request.root = Some("relative".into());
        assert!(map(&request).root.is_none());

        let cancelled = disk_map_cancellable(&s.request(), &mut |_| {}, &AtomicBool::new(true));
        assert!(cancelled.cancelled && cancelled.root.is_none());
    }

    #[test]
    fn maps_a_disk_root_without_marking_it_movable() {
        let s = Sandbox::new("volume");
        s.write("disk/Backups/2020.zip", 500_000);
        s.write("disk/System Volume Information/x", 500_000);
        let root = ScanRoot {
            path: s.base.join("disk"),
            kind: RootKind::Volume,
        };
        let home = s.base.join("home");
        let result = map_root(
            &s.request(),
            &root,
            &home,
            &mut |_| {},
            &AtomicBool::new(false),
        );
        let tree = result.root.unwrap();
        assert!(tree.protected, "a disk's root never moves");
        assert!(!child(&tree, "Backups").protected);
        assert!(child(&tree, "System Volume Information").protected);
    }
}
