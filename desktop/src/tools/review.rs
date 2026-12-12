//! "More to review" on the overview. Once a scan's results are on screen, the large
//! files and duplicates tools look at the home folder with the thresholds their pages
//! use, and the branches tool lists the project folders, one after the other and off the
//! UI thread. Each row opens its tool page. None of this is cleaned with the scan's items.
//!
//! The same engine calls as the tool pages give the same numbers. A tool page that was
//! never searched takes these results, so opening it shows the same list right away.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use allclean_engine::{
    DuplicateGroup, DuplicatesRequest, LargeFilesRequest, find_duplicates_cancellable,
    find_large_files,
};
use gpui::Context;

use crate::app::Root;
use crate::i18n;
use crate::tools::duplicates;

/// One row's result: still looking, found, or the look did not finish.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Look<T> {
    #[default]
    Waiting,
    Ready(T),
    Failed,
}

#[derive(Default)]
pub struct Review {
    /// A look was started after the last scan, so the overview shows the rows.
    pub active: bool,
    /// Smallest size the large files row counts, as the large files page had it.
    pub large_min: u64,
    /// Large files in the home folder: path and size of each.
    pub large: Look<Vec<(String, u64)>>,
    /// Groups of identical files in the home folder.
    pub dupes: Look<Vec<DuplicateGroup>>,
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
}

impl Review {
    /// How many large files and how much they take.
    pub fn large_total(&self) -> Option<(usize, u64)> {
        match &self.large {
            Look::Ready(files) => Some((files.len(), files.iter().map(|(_, size)| size).sum())),
            _ => None,
        }
    }

    /// Space the extra copies take, the same sum the duplicates page shows.
    pub fn wasted(&self) -> Option<u64> {
        match &self.dupes {
            Look::Ready(groups) => Some(groups.iter().map(|g| g.wasted).sum()),
            _ => None,
        }
    }

    /// Takes what was cleaned anywhere off these rows too.
    pub fn forget(&mut self, done: &HashSet<&String>) {
        if let Look::Ready(files) = &mut self.large {
            files.retain(|(path, _)| !done.contains(path));
        }
        if let Look::Ready(groups) = &mut self.dupes {
            duplicates::forget_in(groups, done);
        }
    }
}

impl Root {
    /// Starts the look behind "More to review". Called once a scan's results are shown.
    pub(crate) fn start_review(&mut self, cx: &mut Context<Self>) {
        self.stop_review();
        let cancel = Arc::new(AtomicBool::new(false));
        self.review = Review {
            active: true,
            large_min: self.large.min_size,
            generation: self.review.generation + 1,
            cancel: Some(cancel.clone()),
            ..Review::default()
        };
        self.review_large(self.review.generation, cancel, cx);
    }

    /// Stops the look, with the scan. The rows go away until the next scan finishes.
    pub(crate) fn stop_review(&mut self) {
        if let Some(cancel) = self.review.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.review.generation += 1;
        self.review.active = false;
    }

    fn review_current(&self, generation: u64) -> bool {
        self.review.active && self.review.generation == generation
    }

    fn review_large(&mut self, generation: u64, cancel: Arc<AtomicBool>, cx: &mut Context<Self>) {
        let (min_size, min_age) = (self.large.min_size, self.large.min_age);
        let request = LargeFilesRequest {
            lang: i18n::lang(),
            rules: self.settings.engine_rules(),
            min_size_bytes: min_size,
            root: None,
            min_age_days: min_age,
            ..LargeFilesRequest::default()
        };
        self.run(
            cx,
            move |_| find_large_files(&request, &mut |_| {}),
            |_, _, _| {},
            move |this, result, cx| {
                if !this.review_current(generation) {
                    return;
                }
                this.review.large = match result {
                    Some(result) => {
                        let found = result.items.iter().map(|f| (f.path.clone(), f.size));
                        let found = Look::Ready(found.collect());
                        this.large.adopt(result.items, min_size, min_age);
                        found
                    }
                    None => Look::Failed,
                };
                cx.notify();
                if !cancel.load(Ordering::Relaxed) {
                    this.review_dupes(generation, cancel, cx);
                }
            },
        );
    }

    fn review_dupes(&mut self, generation: u64, cancel: Arc<AtomicBool>, cx: &mut Context<Self>) {
        let min_size = self.dupes.min_size;
        let request = DuplicatesRequest {
            rules: self.settings.engine_rules(),
            root: None,
            min_size_bytes: min_size,
            ..DuplicatesRequest::default()
        };
        let worker_cancel = cancel.clone();
        self.run(
            cx,
            move |_| find_duplicates_cancellable(&request, &mut |_| {}, &worker_cancel),
            |_, _, _| {},
            move |this, result, cx| {
                if !this.review_current(generation) {
                    return;
                }
                match result {
                    Some(result) if result.cancelled => return,
                    Some(result) => {
                        this.review.dupes = Look::Ready(result.groups.clone());
                        this.dupes.adopt(result.groups, result.truncated, min_size);
                    }
                    None => this.review.dupes = Look::Failed,
                }
                cx.notify();
                if !cancel.load(Ordering::Relaxed) {
                    this.review.cancel = None;
                    // The branches page lists every project folder with no threshold, so
                    // its own list is the row's number, and it stays right after deleting.
                    this.load_branches(cx);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(paths: &[&str], size: u64) -> DuplicateGroup {
        DuplicateGroup {
            size,
            wasted: size * (paths.len() as u64 - 1),
            files: paths
                .iter()
                .map(|p| allclean_engine::DuplicateFile {
                    path: (*p).into(),
                    name: (*p).into(),
                    modified: None,
                    protected: false,
                    keep: false,
                })
                .collect(),
        }
    }

    #[test]
    fn rows_wait_until_their_look_ends() {
        let review = Review::default();
        assert_eq!(review.large_total(), None);
        assert_eq!(review.wasted(), None);
    }

    #[test]
    fn cleaned_files_leave_the_rows() {
        let mut review = Review {
            large: Look::Ready(vec![("/a".into(), 10), ("/b".into(), 20)]),
            dupes: Look::Ready(vec![group(&["/c", "/d"], 5), group(&["/e", "/f", "/g"], 7)]),
            ..Review::default()
        };
        assert_eq!(review.large_total(), Some((2, 30)));
        assert_eq!(review.wasted(), Some(5 + 14));
        let (a, d, g) = ("/a".to_string(), "/d".to_string(), "/g".to_string());
        review.forget(&[&a, &d, &g].into_iter().collect());
        assert_eq!(review.large_total(), Some((1, 20)));
        // The first group has one copy left and goes; the second frees one copy less.
        assert_eq!(review.wasted(), Some(7));
    }
}
