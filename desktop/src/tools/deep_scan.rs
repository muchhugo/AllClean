//! The groups a full or custom scan runs once the quick results are on screen: branches,
//! large files and duplicates. Each one runs the very search its page runs, one after the
//! other and off the UI thread, and its result fills that page. So the number in the
//! sidebar, the card on the overview and the page always agree, and opening the page
//! needs no new search. The Cancel that stops the scan stops these too.
//!
//! Nothing found here is ever chosen for cleaning: each page waits for the user to pick.

use std::time::Instant;

use gpui::Context;

use crate::app::{Phase, Root};
use crate::settings::ScanGroup;

#[derive(Default)]
pub struct DeepScan {
    /// Groups still to run, in the order they run.
    queue: Vec<ScanGroup>,
    /// The group running now.
    running: Option<ScanGroup>,
    /// How many groups this scan runs, for "2 of 3".
    total: usize,
    /// When the whole scan started, quick part included.
    started: Option<Instant>,
}

impl DeepScan {
    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    pub fn running(&self) -> Option<ScanGroup> {
        self.running
    }

    pub fn is_waiting(&self, group: ScanGroup) -> bool {
        self.queue.contains(&group)
    }

    /// Where the running group is in the scan, from 1, and how many groups it runs.
    pub fn step(&self) -> (usize, usize) {
        (self.total - self.queue.len(), self.total)
    }
}

/// What a group shows in the sidebar and on its overview card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupState {
    /// Not part of any scan yet, and its page was never searched.
    NotScanned,
    /// Part of the running scan, after the group running now.
    Waiting,
    Running,
    Nothing,
    /// What its page lists that may go: the space it takes (0 when it has no size, like
    /// branches) and how many things to look at.
    Found {
        size: u64,
        count: usize,
    },
    Failed,
    /// No git on this computer, or no repositories in the project folders.
    Unavailable,
}

impl Root {
    /// Runs `groups` one after the other, the quick results being on screen already.
    pub(crate) fn start_deep_scan(
        &mut self,
        groups: Vec<ScanGroup>,
        started: Instant,
        cx: &mut Context<Self>,
    ) {
        self.deep = DeepScan {
            total: groups.len(),
            queue: groups,
            running: None,
            started: Some(started),
        };
        self.next_group(cx);
    }

    fn next_group(&mut self, cx: &mut Context<Self>) {
        if self.deep.queue.is_empty() {
            self.deep.running = None;
            if let Some(started) = self.deep.started.take() {
                // The time on the overview covers the whole scan.
                self.last_scan_secs = started.elapsed().as_secs_f64().round() as u64;
            }
            cx.notify();
            return;
        }
        let group = self.deep.queue.remove(0);
        self.deep.running = Some(group);
        // A scan looks at the home folder, whatever disk the page showed last.
        match group {
            ScanGroup::Branches => self.load_branches(cx),
            ScanGroup::LargeFiles => {
                self.large.place = None;
                self.find_large(cx);
            }
            ScanGroup::Duplicates => {
                self.dupes.place = None;
                self.find_dupes(cx);
            }
        }
        cx.notify();
    }

    /// Called by each tool when its search ends; moves the scan on if it was waiting for it.
    pub(crate) fn group_finished(&mut self, group: ScanGroup, cx: &mut Context<Self>) {
        if self.deep.running == Some(group) {
            self.next_group(cx);
        }
        // Its list now counts in the total the tray shows.
        self.totals_changed();
    }

    /// Stops the group running now and drops the rest. Pages keep what they already had,
    /// except the one that was searching, which goes back to waiting for a search.
    pub(crate) fn stop_deep_scan(&mut self, cx: &mut Context<Self>) {
        self.deep.queue.clear();
        self.deep.started = None;
        match self.deep.running.take() {
            Some(ScanGroup::Branches) => self.abort_branches(),
            Some(ScanGroup::LargeFiles) => self.abort_large(),
            Some(ScanGroup::Duplicates) => self.abort_dupes(),
            None => {}
        }
        cx.notify();
    }

    pub fn group_state(&self, group: ScanGroup) -> GroupState {
        if self.deep.running == Some(group) {
            return GroupState::Running;
        }
        if self.deep.is_waiting(group) {
            return GroupState::Waiting;
        }
        let phase = match group {
            ScanGroup::LargeFiles => self.large.phase,
            ScanGroup::Duplicates => self.dupes.phase,
            ScanGroup::Branches => self.branches.phase,
        };
        match phase {
            Phase::Idle => GroupState::NotScanned,
            Phase::Loading => GroupState::Running,
            Phase::Failed => GroupState::Failed,
            Phase::Loaded => self.group_found(group),
        }
    }

    fn group_found(&self, group: ScanGroup) -> GroupState {
        let (size, count) = match group {
            // Files in Never delete stay listed on the page but can't go, so they don't count.
            ScanGroup::LargeFiles => {
                let movable = self.large.items.iter().filter(|f| !f.protected);
                movable.fold((0, 0), |(size, count), f| (size + f.size, count + 1))
            }
            ScanGroup::Duplicates => (self.dupes.wasted(), self.dupes.groups.len()),
            ScanGroup::Branches => {
                let state = &self.branches;
                if !state.git_available || (state.branches.is_empty() && state.worktrees.is_empty())
                {
                    return GroupState::Unavailable;
                }
                (0, state.merged_count() + state.worktrees.len())
            }
        };
        if count == 0 {
            GroupState::Nothing
        } else {
            GroupState::Found { size, count }
        }
    }

    /// The latest line from the search of a running group, like the folder it is in.
    pub fn group_progress(&self, group: ScanGroup) -> &str {
        match group {
            ScanGroup::LargeFiles => &self.large.progress,
            ScanGroup::Duplicates => &self.dupes.progress,
            ScanGroup::Branches => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_count_from_one() {
        let mut deep = DeepScan {
            queue: vec![ScanGroup::LargeFiles, ScanGroup::Duplicates],
            running: Some(ScanGroup::Branches),
            total: 3,
            started: None,
        };
        assert_eq!(deep.step(), (1, 3));
        assert!(deep.is_busy());
        assert!(deep.is_waiting(ScanGroup::Duplicates));
        assert!(!deep.is_waiting(ScanGroup::Branches));
        deep.queue.remove(0);
        deep.running = Some(ScanGroup::LargeFiles);
        assert_eq!(deep.step(), (2, 3));
    }
}
