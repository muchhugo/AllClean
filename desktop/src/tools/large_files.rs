//! The large files tool: what to look for, what was found and what is chosen.

use std::cmp::Reverse;
use std::collections::HashSet;

use allclean_engine::{FileKind, LargeFile, LargeFilesRequest, TrashTarget, find_large_files};
use gpui::Context;

use crate::app::{CleanPlan, Phase, Root};
use crate::i18n;
use crate::tools::places::{self, Place};

/// Sizes offered on the large files page.
pub const SIZES: [u64; 4] = [100_000_000, 500_000_000, 1_000_000_000, 5_000_000_000];
/// "Not used for" choices, in days. `None` takes any file.
pub const AGES: [Option<u32>; 4] = [None, Some(90), Some(180), Some(365)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sort {
    /// Biggest first.
    Size,
    /// Oldest first.
    Date,
}

pub struct LargeFiles {
    pub place: Place,
    pub min_size: u64,
    pub min_age: Option<u32>,
    /// Only this kind is shown, when set.
    pub kind: Option<FileKind>,
    pub sort: Sort,
    pub items: Vec<LargeFile>,
    pub selected: HashSet<String>,
    pub phase: Phase,
    pub progress: String,
    /// Where the files on screen were found, which may differ from `place` after a change.
    searched: Place,
    generation: u64,
}

impl Default for LargeFiles {
    fn default() -> Self {
        LargeFiles {
            place: None,
            min_size: SIZES[1],
            min_age: None,
            kind: None,
            sort: Sort::Size,
            items: Vec::new(),
            selected: HashSet::new(),
            phase: Phase::Idle,
            progress: String::new(),
            searched: None,
            generation: 0,
        }
    }
}

impl LargeFiles {
    /// The files shown: of the chosen kind, in the chosen order.
    pub fn visible(&self) -> Vec<&LargeFile> {
        self.items
            .iter()
            .filter(|f| self.kind.is_none_or(|kind| f.kind == kind))
            .collect()
    }

    /// Kinds found, each with how many files, biggest group first.
    pub fn kinds(&self) -> Vec<(FileKind, usize)> {
        let mut kinds: Vec<(FileKind, usize)> = Vec::new();
        for file in &self.items {
            match kinds.iter_mut().find(|(kind, _)| *kind == file.kind) {
                Some((_, count)) => *count += 1,
                None => kinds.push((file.kind, 1)),
            }
        }
        kinds.sort_by_key(|(_, count)| Reverse(*count));
        kinds
    }

    /// The chosen files that are shown and may be moved.
    fn chosen(&self) -> impl Iterator<Item = &LargeFile> {
        self.visible()
            .into_iter()
            .filter(|f| !f.protected && self.selected.contains(&f.path))
    }

    pub fn chosen_total(&self) -> (usize, u64) {
        self.chosen().fold((0, 0), |(n, s), f| (n + 1, s + f.size))
    }

    /// The paths a "select all" acts on: every shown file that may be moved.
    pub fn selectable(&self) -> Vec<String> {
        self.visible()
            .into_iter()
            .filter(|f| !f.protected)
            .map(|f| f.path.clone())
            .collect()
    }

    pub fn plan(&self) -> CleanPlan {
        CleanPlan {
            targets: self
                .chosen()
                .map(|f| {
                    let target = TrashTarget {
                        path: f.path.clone(),
                        git_repo: None,
                    };
                    (target, f.size)
                })
                .collect(),
            volumes: places::trash_volumes(&self.searched),
        }
    }

    pub fn forget(&mut self, done: &HashSet<&String>) {
        self.items.retain(|f| !done.contains(&f.path));
        self.selected.retain(|p| !done.contains(p));
    }

    /// Takes the home folder's files found for the overview, when this page was never
    /// searched and would search the same way, so it opens on the same list.
    pub fn adopt(&mut self, items: Vec<LargeFile>, min_size: u64, min_age: Option<u32>) {
        if self.phase == Phase::Idle
            && self.place.is_none()
            && self.min_size == min_size
            && self.min_age == min_age
        {
            self.items = items;
            self.sort_items();
            self.searched = None;
            self.phase = Phase::Loaded;
        }
    }

    fn sort_items(&mut self) {
        match self.sort {
            Sort::Size => self.items.sort_by_key(|f| Reverse(f.size)),
            Sort::Date => self.items.sort_by(|a, b| {
                let when = |f: &LargeFile| f.modified.unwrap_or(f64::MAX);
                when(a).total_cmp(&when(b)).then(b.size.cmp(&a.size))
            }),
        }
    }
}

impl Root {
    pub fn set_large_place(&mut self, place: Place, cx: &mut Context<Self>) {
        self.large.place = place;
        self.search_large_again(cx);
    }

    pub fn set_large_min(&mut self, size: u64, cx: &mut Context<Self>) {
        self.large.min_size = size;
        self.search_large_again(cx);
    }

    pub fn set_large_age(&mut self, age: Option<u32>, cx: &mut Context<Self>) {
        self.large.min_age = age;
        self.search_large_again(cx);
    }

    pub fn set_large_kind(&mut self, kind: Option<FileKind>, cx: &mut Context<Self>) {
        self.large.kind = kind;
        cx.notify();
    }

    pub fn set_large_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        self.large.sort = sort;
        self.large.sort_items();
        cx.notify();
    }

    /// After a search, a new choice searches again right away; before one, it only waits.
    fn search_large_again(&mut self, cx: &mut Context<Self>) {
        if self.large.phase == Phase::Idle {
            cx.notify();
        } else {
            self.find_large(cx);
        }
    }

    pub fn find_large(&mut self, cx: &mut Context<Self>) {
        // A newer search wins: the one still running is left to finish and ignored.
        self.large.generation += 1;
        let generation = self.large.generation;
        self.large.phase = Phase::Loading;
        self.large.selected.clear();
        self.large.kind = None;
        self.large.progress.clear();
        let place = self.large.place.clone();
        let request = LargeFilesRequest {
            lang: i18n::lang(),
            rules: self.settings.engine_rules(),
            min_size_bytes: self.large.min_size,
            root: place.clone(),
            min_age_days: self.large.min_age,
            ..LargeFilesRequest::default()
        };
        self.run(
            cx,
            move |progress| find_large_files(&request, &mut |m| progress.set(m)),
            move |this, message, cx| {
                if this.large.generation == generation {
                    this.large.progress = message;
                    cx.notify();
                }
            },
            move |this, result, cx| {
                if this.large.generation != generation {
                    return;
                }
                this.large.progress.clear();
                this.large.searched = place;
                match result {
                    Some(result) => {
                        this.large.items = result.items;
                        this.large.sort_items();
                        this.large.phase = Phase::Loaded;
                    }
                    None => {
                        this.large.items.clear();
                        this.large.phase = Phase::Failed;
                    }
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub fn set_large_selected(&mut self, path: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.large.selected.insert(path.to_string());
        } else {
            self.large.selected.remove(path);
        }
        cx.notify();
    }

    pub fn set_all_large(&mut self, paths: Vec<String>, on: bool, cx: &mut Context<Self>) {
        for path in paths {
            if on {
                self.large.selected.insert(path);
            } else {
                self.large.selected.remove(&path);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, size: u64, modified: f64, kind: FileKind) -> LargeFile {
        LargeFile {
            path: path.into(),
            name: path.into(),
            size,
            modified: Some(modified),
            age_days: 0,
            kind,
            protected: false,
        }
    }

    fn sample() -> LargeFiles {
        LargeFiles {
            items: vec![
                file("/a", 10, 300.0, FileKind::Video),
                file("/b", 30, 100.0, FileKind::Video),
                file("/c", 20, 200.0, FileKind::Archive),
            ],
            phase: Phase::Loaded,
            ..LargeFiles::default()
        }
    }

    #[test]
    fn sorts_by_size_or_by_oldest() {
        let mut large = sample();
        large.sort_items();
        let paths = |l: &LargeFiles| l.items.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&large), ["/b", "/c", "/a"]);
        large.sort = Sort::Date;
        large.sort_items();
        assert_eq!(paths(&large), ["/b", "/c", "/a"]);
        large.items[0].modified = Some(400.0);
        large.sort_items();
        assert_eq!(paths(&large), ["/c", "/a", "/b"]);
    }

    #[test]
    fn only_shown_files_are_cleaned() {
        let mut large = sample();
        large.selected = ["/a", "/c"].iter().map(|s| s.to_string()).collect();
        large.kind = Some(FileKind::Video);
        assert_eq!(large.chosen_total(), (1, 10));
        assert_eq!(
            large.kinds(),
            vec![(FileKind::Video, 2), (FileKind::Archive, 1)]
        );
    }

    #[test]
    fn files_from_another_disk_open_up_that_disk() {
        let mut large = sample();
        large.searched = Some("/mnt/data".into());
        large.selected.insert("/a".into());
        assert_eq!(large.plan().volumes, vec!["/mnt/data".to_string()]);
    }
}
