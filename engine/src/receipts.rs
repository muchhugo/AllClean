//! What one cleanup moved to the Trash, kept while the app runs, so the person can empty
//! just those items from the Trash, or put them back where they were.
//!
//! Nothing else in the Trash is ever touched. An item is acted on only while it is still
//! the very thing this app moved: the same entry the system listed for it (Windows,
//! Linux), or the same file at the place the system said it went (macOS). Receipts live
//! in memory only, so they end with the app.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use trash::TrashItem;

use crate::fsutil;
use crate::sweep;

/// One cleanup's items in the Trash, as the interface sees them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: u64,
    /// Items this cleanup moved to the Trash that can be emptied or put back.
    pub count: usize,
}

/// Which receipt to empty from the Trash or put back.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReceiptRequest {
    pub receipt: u64,
}

/// What emptying or putting back a receipt did, by each item's original path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptOutcome {
    /// Emptied from the Trash for good, or back where they were.
    pub done: Vec<String>,
    /// Still in the Trash: the system refused, or something new took the old place.
    /// The receipt keeps them, so trying again is possible.
    pub failed: Vec<String>,
    /// No longer in the Trash as this app left it (emptied, or put back some other way):
    /// left alone, and forgotten.
    pub gone: Vec<String>,
}

/// What a receipt can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Empty,
    PutBack,
}

/// Device and inode of a file, so a place in the Trash is known to still hold the same file.
type FileKey = Option<(u64, u64)>;

/// Where one moved item sits in the Trash.
#[derive(Clone, Debug)]
enum Spot {
    /// The place the system said it went (macOS), and which file it was.
    At { path: PathBuf, file: FileKey },
    /// The system's own entry for it (Windows, Linux).
    Listed(TrashItem),
}

#[derive(Clone, Debug)]
struct Moved {
    original: PathBuf,
    spot: Spot,
}

/// The Trash as the system lists it: Windows' Recycle Bin and the Linux trash folders.
pub(crate) trait Bin {
    fn list(&self) -> io::Result<Vec<TrashItem>>;
    fn purge(&self, item: TrashItem) -> io::Result<()>;
    fn restore(&self, item: TrashItem) -> io::Result<()>;
}

/// This computer's Trash. The Mac's can't be listed: there, the move says where it went.
pub(crate) struct SystemBin;

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
impl Bin for SystemBin {
    fn list(&self) -> io::Result<Vec<TrashItem>> {
        trash::os_limited::list().map_err(io::Error::other)
    }

    fn purge(&self, item: TrashItem) -> io::Result<()> {
        trash::os_limited::purge_all([item]).map_err(io::Error::other)
    }

    fn restore(&self, item: TrashItem) -> io::Result<()> {
        trash::os_limited::restore_all([item]).map_err(io::Error::other)
    }
}

#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
impl Bin for SystemBin {
    fn list(&self) -> io::Result<Vec<TrashItem>> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn purge(&self, _: TrashItem) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn restore(&self, _: TrashItem) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

/// Notes what one cleanup moves to the Trash, while it moves it.
pub(crate) struct Recorder<'b> {
    bin: &'b dyn Bin,
    /// Entries in the Trash before the first move. Only new entries can be ours.
    before: RefCell<Option<Option<HashSet<OsString>>>>,
    /// Each moved item's original place, and where it went when the system says.
    moved: RefCell<Vec<(PathBuf, Option<PathBuf>)>>,
}

impl<'b> Recorder<'b> {
    pub(crate) fn new(bin: &'b dyn Bin) -> Recorder<'b> {
        Recorder {
            bin,
            before: RefCell::new(None),
            moved: RefCell::new(Vec::new()),
        }
    }

    /// Moves `path` with `to_trash`, which gives back where it went when the system says,
    /// and notes it once it went.
    pub(crate) fn trash(
        &self,
        path: &Path,
        to_trash: &dyn Fn(&Path) -> io::Result<Option<PathBuf>>,
    ) -> io::Result<()> {
        self.before
            .borrow_mut()
            .get_or_insert_with(|| self.bin.list().ok().map(|l| ids(&l)));
        let original = full_path(path);
        let landed = to_trash(path)?;
        self.moved.borrow_mut().push((original, landed));
        Ok(())
    }

    /// Keeps what went to the Trash under a new receipt. None when nothing went, or
    /// when where it went can't be told.
    pub(crate) fn finish(self) -> Option<Receipt> {
        let moved = self.resolve();
        keep(moved)
    }

    fn resolve(self) -> Vec<Moved> {
        let mut found = Vec::new();
        let mut unlisted = Vec::new();
        for (original, landed) in self.moved.into_inner() {
            match landed {
                Some(path) => {
                    if let Some(file) = file_key(&path) {
                        let spot = Spot::At {
                            path,
                            file: Some(file),
                        };
                        found.push(Moved { original, spot });
                    }
                }
                None => unlisted.push(original),
            }
        }
        let before = self.before.into_inner().flatten();
        if unlisted.is_empty() {
            return found;
        }
        let (Some(before), Ok(now)) = (before, self.bin.list()) else {
            return found;
        };
        for item in now.into_iter().filter(|i| !before.contains(&i.id)) {
            let at = unlisted
                .iter()
                .position(|o| same_place(o, &item.original_path()));
            if let Some(at) = at {
                let original = unlisted.swap_remove(at);
                found.push(Moved {
                    original,
                    spot: Spot::Listed(item),
                });
            }
        }
        found
    }
}

fn ids(items: &[TrashItem]) -> HashSet<OsString> {
    items.iter().map(|i| i.id.clone()).collect()
}

/// The path with its folder resolved, as the system notes the original place.
fn full_path(path: &Path) -> PathBuf {
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => fsutil::real_path(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Windows ignores case in paths.
fn same_place(a: &Path, b: &Path) -> bool {
    let (a, b) = (full_path(a), full_path(b));
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

fn file_key(path: &Path) -> FileKey {
    let meta = std::fs::symlink_metadata(path).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

/// A Mac Trash folder: `~/.Trash`, or `.Trashes` at the top of another disk.
fn in_a_trash(path: &Path) -> bool {
    path.components().any(|c| match c {
        Component::Normal(name) => name == ".Trash" || name == ".Trashes",
        _ => false,
    })
}

struct Kept {
    next: u64,
    receipts: BTreeMap<u64, Vec<Moved>>,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept {
    next: 1,
    receipts: BTreeMap::new(),
});

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn keep(moved: Vec<Moved>) -> Option<Receipt> {
    if moved.is_empty() {
        return None;
    }
    let mut kept = kept();
    let id = kept.next;
    kept.next += 1;
    let count = moved.len();
    kept.receipts.insert(id, moved);
    Some(Receipt { id, count })
}

/// Empties from the Trash, for good, only the items the cleanup behind `receipt` moved
/// there and that are still there as it left them.
pub fn empty_from_trash(receipt: u64) -> ReceiptOutcome {
    settle(receipt, Action::Empty, &SystemBin)
}

/// Puts the items the cleanup behind `receipt` moved to the Trash back where they were.
/// An item whose old place holds something new stays in the Trash.
pub fn put_back(receipt: u64) -> ReceiptOutcome {
    settle(receipt, Action::PutBack, &SystemBin)
}

fn settle(receipt: u64, action: Action, bin: &dyn Bin) -> ReceiptOutcome {
    let Some(items) = kept().receipts.remove(&receipt) else {
        return ReceiptOutcome::default();
    };
    let listed = items
        .iter()
        .any(|m| matches!(m.spot, Spot::Listed(_)))
        .then(|| bin.list());
    let listed = listed.as_ref().map(|l| l.as_deref());
    let mut outcome = ReceiptOutcome::default();
    let mut left = Vec::new();
    for moved in items {
        let name = moved.original.to_string_lossy().into_owned();
        match still_there(&moved, listed) {
            Found::Gone => outcome.gone.push(name),
            Found::Unknown => {
                outcome.failed.push(name);
                left.push(moved);
            }
            Found::Here(item) => match act(action, &moved, item, bin) {
                Ok(()) => outcome.done.push(name),
                Err(_) => {
                    outcome.failed.push(name);
                    left.push(moved);
                }
            },
        }
    }
    if !left.is_empty() {
        kept().receipts.insert(receipt, left);
    }
    outcome
}

enum Found {
    /// Still in the Trash as this app left it; the system's entry when it lists one.
    Here(Option<TrashItem>),
    Gone,
    /// The Trash could not be read.
    Unknown,
}

fn still_there(moved: &Moved, listed: Option<Result<&[TrashItem], &io::Error>>) -> Found {
    match &moved.spot {
        Spot::At { path, file } => {
            if in_a_trash(path) && file.is_some() && file_key(path) == *file {
                Found::Here(None)
            } else {
                Found::Gone
            }
        }
        Spot::Listed(ours) => {
            let Some(Ok(now)) = listed else {
                return Found::Unknown;
            };
            now.iter()
                .find(|i| i.id == ours.id && same_place(&i.original_path(), &moved.original))
                .map_or(Found::Gone, |i| Found::Here(Some(i.clone())))
        }
    }
}

fn act(action: Action, moved: &Moved, item: Option<TrashItem>, bin: &dyn Bin) -> io::Result<()> {
    if action == Action::PutBack && std::fs::symlink_metadata(&moved.original).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    match (action, item, &moved.spot) {
        (Action::Empty, Some(item), _) => bin.purge(item),
        (Action::PutBack, Some(item), _) => bin.restore(item),
        (Action::Empty, None, Spot::At { path, .. }) => sweep::remove_what_can_go(path),
        (Action::PutBack, None, Spot::At { path, .. }) => std::fs::rename(path, &moved.original),
        (_, None, Spot::Listed(_)) => Err(io::ErrorKind::NotFound.into()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A Trash that lives in a folder and lists like the system's: each item gets a new id,
    /// and its original place.
    pub(crate) struct FakeBin {
        dir: PathBuf,
        items: RefCell<Vec<(TrashItem, PathBuf)>>,
        next: RefCell<u32>,
    }

    impl FakeBin {
        pub(crate) fn new(dir: &Path) -> FakeBin {
            std::fs::create_dir_all(dir).unwrap();
            FakeBin {
                dir: dir.to_path_buf(),
                items: RefCell::new(Vec::new()),
                next: RefCell::new(0),
            }
        }

        /// Moves `path` in, as a person or another app would.
        pub(crate) fn take(&self, path: &Path) -> io::Result<Option<PathBuf>> {
            let mut next = self.next.borrow_mut();
            *next += 1;
            let stored = self.dir.join(format!("{next}"));
            std::fs::rename(path, &stored)?;
            let full = full_path(path);
            let item = TrashItem {
                id: stored.clone().into_os_string(),
                name: full.file_name().unwrap().to_os_string(),
                original_parent: full.parent().unwrap().to_path_buf(),
                time_deleted: 0,
            };
            self.items.borrow_mut().push((item, stored));
            Ok(None)
        }

        fn stored(&self, item: &TrashItem) -> Option<PathBuf> {
            let items = self.items.borrow();
            items
                .iter()
                .find(|(i, _)| i.id == item.id)
                .map(|(_, p)| p.clone())
        }

        fn drop_entry(&self, item: &TrashItem) {
            self.items.borrow_mut().retain(|(i, _)| i.id != item.id);
        }

        pub(crate) fn len(&self) -> usize {
            self.items.borrow().len()
        }
    }

    impl Bin for FakeBin {
        fn list(&self) -> io::Result<Vec<TrashItem>> {
            Ok(self.items.borrow().iter().map(|(i, _)| i.clone()).collect())
        }

        fn purge(&self, item: TrashItem) -> io::Result<()> {
            let stored = self.stored(&item).ok_or(io::ErrorKind::NotFound)?;
            sweep::remove_what_can_go(&stored)?;
            self.drop_entry(&item);
            Ok(())
        }

        fn restore(&self, item: TrashItem) -> io::Result<()> {
            let stored = self.stored(&item).ok_or(io::ErrorKind::NotFound)?;
            std::fs::rename(stored, item.original_path())?;
            self.drop_entry(&item);
            Ok(())
        }
    }

    fn sandbox(name: &str) -> PathBuf {
        let base =
            std::env::temp_dir().join(format!("allclean-receipts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home")).unwrap();
        base
    }

    fn file(path: &Path) -> PathBuf {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
        path.to_path_buf()
    }

    /// Empties `receipt` from `bin`.
    pub(crate) fn empty_from(bin: &FakeBin, receipt: u64) -> ReceiptOutcome {
        settle(receipt, Action::Empty, bin)
    }

    fn record(bin: &FakeBin, paths: &[&Path]) -> Receipt {
        let recorder = Recorder::new(bin);
        for path in paths {
            recorder.trash(path, &|p| bin.take(p)).unwrap();
        }
        recorder.finish().expect("a receipt")
    }

    #[test]
    fn emptying_takes_only_what_this_cleanup_moved() {
        let base = sandbox("empty");
        let bin = FakeBin::new(&base.join("bin"));
        // Already in the Trash before the cleanup, from the very same place.
        let cache = file(&base.join("home/cache/a.bin"));
        bin.take(&cache).unwrap();
        let earlier = bin.list().unwrap()[0].clone();
        file(&cache);
        let other = file(&base.join("home/cache/b.bin"));
        let receipt = record(&bin, &[&cache, &other]);
        assert_eq!(receipt.count, 2);
        // Moved there later by someone else.
        bin.take(&file(&base.join("home/notes.txt"))).unwrap();
        assert_eq!(bin.len(), 4);

        let outcome = settle(receipt.id, Action::Empty, &bin);
        assert_eq!(outcome.done.len(), 2);
        assert_eq!(bin.len(), 2, "the earlier item and the later one stay");
        assert!(bin.stored(&earlier).unwrap().exists());
        // A receipt is used once.
        assert_eq!(
            settle(receipt.id, Action::Empty, &bin),
            ReceiptOutcome::default()
        );
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn putting_back_returns_items_and_keeps_those_whose_place_was_taken() {
        let base = sandbox("put-back");
        let bin = FakeBin::new(&base.join("bin"));
        let a = file(&base.join("home/cache/a.bin"));
        let b = file(&base.join("home/cache/b.bin"));
        let receipt = record(&bin, &[&a, &b]);
        // Something new took b's place since.
        std::fs::write(&b, b"new").unwrap();

        let outcome = settle(receipt.id, Action::PutBack, &bin);
        assert_eq!(
            outcome.done,
            vec![full_path(&a).to_string_lossy().into_owned()]
        );
        assert_eq!(
            outcome.failed,
            vec![full_path(&b).to_string_lossy().into_owned()]
        );
        assert!(a.exists());
        assert_eq!(std::fs::read(&b).unwrap(), b"new");
        // The failed one stays on the receipt: once its place is free, it goes back too.
        std::fs::remove_file(&b).unwrap();
        let again = settle(receipt.id, Action::PutBack, &bin);
        assert_eq!(again.done.len(), 1);
        assert_eq!(std::fs::read(&b).unwrap(), b"x");
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn an_item_already_out_of_the_trash_is_left_alone() {
        let base = sandbox("gone");
        let bin = FakeBin::new(&base.join("bin"));
        let a = file(&base.join("home/a.bin"));
        let receipt = record(&bin, &[&a]);
        // The person emptied the Trash, and the id went with it.
        let item = bin.list().unwrap()[0].clone();
        bin.purge(item).unwrap();
        let outcome = settle(receipt.id, Action::Empty, &bin);
        assert_eq!(outcome.gone.len(), 1);
        assert!(outcome.done.is_empty() && outcome.failed.is_empty());
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn an_unknown_receipt_does_nothing() {
        let base = sandbox("unknown");
        let bin = FakeBin::new(&base.join("bin"));
        bin.take(&file(&base.join("home/a.bin"))).unwrap();
        assert_eq!(
            settle(u64::MAX, Action::Empty, &bin),
            ReceiptOutcome::default()
        );
        assert_eq!(bin.len(), 1);
        std::fs::remove_dir_all(&base).ok();
    }

    /// The Mac's way: the move says where the item went, and only that same file is touched.
    #[test]
    fn a_place_in_the_trash_is_used_only_while_it_holds_the_same_file() {
        let base = sandbox("at");
        let trash = base.join(".Trash");
        std::fs::create_dir_all(&trash).unwrap();
        let bin = FakeBin::new(&base.join("unused"));
        let move_in = |p: &Path| {
            let landed = trash.join(p.file_name().unwrap());
            std::fs::rename(p, &landed).map(|()| Some(landed))
        };
        let a = file(&base.join("home/a.bin"));
        let b = file(&base.join("home/b.bin"));
        let recorder = Recorder::new(&bin);
        recorder.trash(&a, &move_in).unwrap();
        recorder.trash(&b, &move_in).unwrap();
        let receipt = recorder.finish().unwrap();
        // b left the Trash, and another file now has its name there. Written first, so it
        // can't get b's inode number back.
        std::fs::write(trash.join("new"), b"someone else's").unwrap();
        std::fs::rename(trash.join("new"), trash.join("b.bin")).unwrap();

        let outcome = settle(receipt.id, Action::Empty, &bin);
        assert_eq!(outcome.done.len(), 1);
        assert_eq!(outcome.gone.len(), 1);
        assert!(!trash.join("a.bin").exists());
        assert!(trash.join("b.bin").exists());
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn a_place_outside_a_trash_folder_is_never_touched() {
        let base = sandbox("outside");
        let bin = FakeBin::new(&base.join("unused"));
        let elsewhere = base.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let a = file(&base.join("home/a.bin"));
        let recorder = Recorder::new(&bin);
        recorder
            .trash(&a, &|p| {
                let landed = elsewhere.join("a.bin");
                std::fs::rename(p, &landed).map(|()| Some(landed))
            })
            .unwrap();
        let receipt = recorder.finish().unwrap();
        let outcome = settle(receipt.id, Action::Empty, &bin);
        assert_eq!(outcome.gone.len(), 1);
        assert!(elsewhere.join("a.bin").exists());
        std::fs::remove_dir_all(&base).ok();
    }

    /// The JSON bridge the Mac app uses: an unknown receipt does nothing on either call.
    #[test]
    fn the_bridge_answers_with_an_outcome() {
        let payload = std::ffi::CString::new(r#"{"receipt": 18446744073709551615}"#).unwrap();
        for call in [
            crate::ffi::allclean_empty_from_trash,
            crate::ffi::allclean_put_back,
        ] {
            let wire: serde_json::Value = unsafe {
                let ptr = call(payload.as_ptr());
                assert!(!ptr.is_null());
                let text = std::ffi::CStr::from_ptr(ptr).to_bytes().to_vec();
                crate::ffi::allclean_free_string(ptr);
                serde_json::from_slice(&text).unwrap()
            };
            assert_eq!(
                wire,
                serde_json::json!({"done": [], "failed": [], "gone": []})
            );
        }
    }

    #[test]
    fn nothing_moved_gives_no_receipt() {
        let base = sandbox("none");
        let bin = FakeBin::new(&base.join("bin"));
        assert!(Recorder::new(&bin).finish().is_none());
        std::fs::remove_dir_all(&base).ok();
    }
}
