//! What "can be freed" adds up to on the overview and in the sidebar: the cleanup
//! categories plus what the scan groups found. The tray shows only the cleanup part. The groups are never chosen for
//! cleaning, so the screens show them apart, as something to look at first.
//!
//! The same bytes can turn up in more than one list: an old installer in Downloads is also a
//! large file, and a repeated copy can be a large file too. Each path counts once, in the
//! first list that holds it, in this order: cleanup items, large files, duplicates. Branches
//! add nothing: their clean worktrees are cleanup items already (Developer), and a branch
//! itself takes next to no space.
//!
//! Items AllClean only shows, because removing them needs an administrator, never count:
//! no clean can take them. Their size is kept apart, for a line of its own.
//!
//! The Privacy category (history, cookies, recent items) is about what browsers remember,
//! not space, so it never counts here either.
//!
//! Still counted twice, as not worth the cost to find: copies that the file system cloned,
//! which share their blocks on disk, and hard links to one file that sit in two different
//! items (inside one item the engine counts a file once).

use std::collections::HashSet;
use std::path::Path;

use allclean_engine::{Category, DuplicateGroup, Item, LargeFile};

use crate::app::{CATEGORIES, Root};
use crate::settings::ScanGroup;
use crate::tools::admin_clean;
use crate::tools::deep_scan::GroupState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Freeable {
    /// The cleanup categories, as their pages list them.
    pub cleanup: u64,
    /// The large files that may go, less what the cleanup holds.
    pub large_files: u64,
    /// The extra copies, less those that can't go or that a list before counted.
    pub duplicates: u64,
    /// Cleanup items that are only shown, because removing them needs an administrator.
    /// Not part of [`Freeable::total`].
    pub needs_admin: u64,
}

impl Freeable {
    /// What the scan groups add, the part to look at before anything goes.
    pub fn review(&self) -> u64 {
        self.large_files + self.duplicates
    }

    pub fn total(&self) -> u64 {
        self.cleanup + self.review()
    }

    /// The figure the tray shows: only what cleaning takes. Large files and duplicates are
    /// the person's own files, so a figure that held them would read as junk.
    pub fn tray(&self) -> u64 {
        self.cleanup
    }

    /// A group's share of [`Freeable::review`].
    pub fn share(&self, group: ScanGroup) -> u64 {
        match group {
            ScanGroup::LargeFiles => self.large_files,
            ScanGroup::Duplicates => self.duplicates,
            ScanGroup::Branches => 0,
        }
    }
}

/// Adds up the lists. `large` and `duplicates` are `None` when their page has nothing to show.
pub fn add_up(
    items: &[Item],
    large: Option<&[LargeFile]>,
    duplicates: Option<(&[DuplicateGroup], u64)>,
) -> Freeable {
    let (shown_only, cleanable): (Vec<&Item>, Vec<&Item>) = items
        .iter()
        .filter(|i| i.category != Category::Privacy)
        .partition(|i| i.read_only);
    let mut counted: HashSet<&str> = cleanable.iter().map(|i| i.path.as_str()).collect();
    let cleanup = cleanable_size(cleanable);
    let needs_admin = shown_only.iter().map(|i| i.size).sum();

    let mut large_files = 0;
    for file in large.unwrap_or_default() {
        if !file.protected && !covers(&counted, &file.path) {
            large_files += file.size;
            counted.insert(&file.path);
        }
    }

    // The page's figure also counts copies of very large groups that the list cuts short,
    // so it starts from that and takes off the listed copies that don't count here.
    let duplicates = duplicates.map_or(0, |(groups, wasted)| {
        let mut share = wasted;
        for group in groups {
            let kept = group.files.iter().position(|f| f.keep).unwrap_or(0);
            for (index, file) in group.files.iter().enumerate() {
                if index == kept {
                    continue;
                }
                if file.protected || covers(&counted, &file.path) {
                    share = share.saturating_sub(group.size);
                } else {
                    counted.insert(&file.path);
                }
            }
        }
        share
    });

    Freeable {
        cleanup,
        large_files,
        duplicates,
        needs_admin,
    }
}

/// What a clean can take from these items: the read-only ones are only shown.
pub fn cleanable_size<'a>(items: impl IntoIterator<Item = &'a Item>) -> u64 {
    items
        .into_iter()
        .filter(|i| !i.read_only)
        .map(|i| i.size)
        .sum()
}

/// What cleaning everything ticked takes, by cleanup category, in the order the categories
/// show: how many items and their size. Read-only items are only shown, unless a clean as
/// administrator can take them, and categories with nothing ticked are left out. The scan groups (large files, duplicates, branches) have
/// their own lists, so they are never part of it.
pub fn chosen_by_category(
    items: &[Item],
    selected: &HashSet<String>,
) -> Vec<(Category, usize, u64)> {
    CATEGORIES
        .into_iter()
        .map(|category| {
            let chosen = items.iter().filter(|i| {
                i.category == category
                    && admin_clean::can_be_chosen(i)
                    && selected.contains(&i.path)
            });
            chosen.fold((category, 0, 0), |(c, n, size), i| {
                (c, n + 1, size + i.size)
            })
        })
        .filter(|(_, count, _)| *count > 0)
        .collect()
}

/// True when `path`, or a folder it sits in, was counted.
fn covers(counted: &HashSet<&str>, path: &str) -> bool {
    Path::new(path)
        .ancestors()
        .filter_map(Path::to_str)
        .any(|p| !p.is_empty() && counted.contains(p))
}

impl Root {
    /// What can be freed now, read from the same lists the cards and the pages show.
    pub fn freeable(&self) -> Freeable {
        let found = |group| matches!(self.group_state(group), GroupState::Found { .. });
        add_up(
            &self.items,
            found(ScanGroup::LargeFiles).then_some(self.large.items.as_slice()),
            found(ScanGroup::Duplicates)
                .then(|| (self.dupes.groups.as_slice(), self.dupes.wasted())),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allclean_engine::{DuplicateFile, FileKind, TagKind};

    fn item(path: &str, size: u64) -> Item {
        Item {
            path: path.into(),
            name: String::new(),
            category: Category::System,
            size,
            modified: None,
            age_days: 0,
            tag: String::new(),
            tag_kind: TagKind::Cache,
            safe_cache: true,
            preselect: true,
            git_repo: None,
            app_icon: None,
            read_only: false,
            note: None,
            privacy: None,
        }
    }

    fn large(path: &str, size: u64, protected: bool) -> LargeFile {
        LargeFile {
            path: path.into(),
            name: String::new(),
            size,
            modified: None,
            age_days: 0,
            kind: FileKind::Other,
            protected,
        }
    }

    fn copy(path: &str, keep: bool, protected: bool) -> DuplicateFile {
        DuplicateFile {
            path: path.into(),
            name: String::new(),
            modified: None,
            protected,
            keep,
        }
    }

    fn group(size: u64, files: Vec<DuplicateFile>) -> DuplicateGroup {
        DuplicateGroup {
            size,
            wasted: size * (files.len() as u64 - 1),
            files,
        }
    }

    #[test]
    fn everything_ticked_is_split_by_category() {
        let mut browser = item("/home/a/.cache/browser", 30);
        browser.category = Category::Browsers;
        let mut shown_only = item("/var/cache/thing", 500);
        shown_only.category = Category::Browsers;
        shown_only.read_only = true;
        let mut unticked = item("/home/a/proj/target", 700);
        unticked.category = Category::Developer;
        let items = [
            item("/home/a/.cache/x", 100),
            browser,
            item("/home/a/.cache/y", 20),
            shown_only,
            unticked,
        ];
        let selected: HashSet<String> = [
            "/home/a/.cache/x",
            "/home/a/.cache/y",
            "/home/a/.cache/browser",
            "/var/cache/thing",
            "/home/a/movie.mkv",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(
            chosen_by_category(&items, &selected),
            [(Category::System, 2, 120), (Category::Browsers, 1, 30)]
        );
    }

    #[test]
    fn the_tray_counts_only_the_cleanup() {
        let items = [item("/home/a/.cache/x", 100)];
        let files = [large("/home/a/movie.mkv", 1_000, false)];
        let groups = [group(
            50,
            vec![
                copy("/home/a/p1.jpg", true, false),
                copy("/home/a/p2.jpg", false, false),
            ],
        )];
        let freeable = add_up(&items, Some(&files), Some((&groups, 50)));
        assert_eq!(freeable.total(), 1_150);
        assert_eq!(freeable.tray(), 100);
    }

    #[test]
    fn groups_add_to_the_cleanup() {
        let items = [item("/home/a/.cache/x", 100)];
        let files = [large("/home/a/movie.mkv", 1_000, false)];
        let groups = [group(
            50,
            vec![
                copy("/home/a/p1.jpg", true, false),
                copy("/home/a/p2.jpg", false, false),
            ],
        )];
        let freeable = add_up(&items, Some(&files), Some((&groups, 50)));
        assert_eq!(freeable.cleanup, 100);
        assert_eq!(freeable.large_files, 1_000);
        assert_eq!(freeable.duplicates, 50);
        assert_eq!(freeable.review(), 1_050);
        assert_eq!(freeable.total(), 1_150);
    }

    #[test]
    fn privacy_items_are_not_space_to_free() {
        let cookies = Item {
            category: Category::Privacy,
            ..item("/home/a/.config/google-chrome/Default/Network/Cookies", 700)
        };
        // An open browser's item is only shown, but it needs no administrator either.
        let open = Item {
            read_only: true,
            ..cookies.clone()
        };
        let f = add_up(&[item("/home/a/.cache/x", 100), cookies, open], None, None);
        assert_eq!(f.cleanup, 100);
        assert_eq!(f.needs_admin, 0);
    }

    #[test]
    fn a_path_counts_once() {
        // An old installer in Downloads is a cleanup item and a large file; a copy of it is
        // a large file and a duplicate.
        let items = [item("/home/a/Downloads", 900)];
        let files = [
            large("/home/a/Downloads/setup.iso", 800, false),
            large("/home/a/iso/setup-copy.iso", 800, false),
        ];
        let groups = [group(
            800,
            vec![
                copy("/home/a/Downloads/setup.iso", true, false),
                copy("/home/a/iso/setup-copy.iso", false, false),
            ],
        )];
        let freeable = add_up(&items, Some(&files), Some((&groups, 800)));
        assert_eq!(freeable.cleanup, 900);
        assert_eq!(freeable.large_files, 800);
        assert_eq!(freeable.duplicates, 0);
        assert_eq!(freeable.total(), 1_700);
    }

    #[test]
    fn what_cannot_go_does_not_count() {
        let files = [large("/home/a/keep.bin", 500, true)];
        let groups = [group(
            10,
            vec![
                copy("/home/a/a.txt", true, false),
                copy("/home/a/b.txt", false, true),
                copy("/home/a/c.txt", false, false),
            ],
        )];
        let freeable = add_up(&[], Some(&files), Some((&groups, 20)));
        assert_eq!(freeable.large_files, 0);
        assert_eq!(freeable.duplicates, 10);
    }

    #[test]
    fn copies_left_off_the_list_still_count() {
        // A group cut short: the page's figure counts three extra copies, the list shows one.
        let groups = [DuplicateGroup {
            size: 10,
            wasted: 30,
            files: vec![copy("/a", true, false), copy("/b", false, false)],
        }];
        assert_eq!(add_up(&[], None, Some((&groups, 30))).duplicates, 30);
    }

    #[test]
    fn items_that_need_an_administrator_stay_out_of_the_total() {
        let mut journal = item("/var/log/journal", 2_000);
        journal.read_only = true;
        let items = [item("/home/a/.cache/x", 100), journal];
        let freeable = add_up(&items, None, None);
        assert_eq!(freeable.cleanup, 100);
        assert_eq!(freeable.total(), 100);
        assert_eq!(freeable.needs_admin, 2_000);
        assert_eq!(cleanable_size(&items), 100);
    }

    #[test]
    fn groups_without_results_add_nothing() {
        let items = [item("/x", 7)];
        assert_eq!(add_up(&items, None, None).total(), 7);
    }
}
