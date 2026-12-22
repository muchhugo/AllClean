//! The duplicates tool: groups of identical files and which copies the person chose to
//! remove. At least one copy of every group always stays.

use std::cmp::Reverse;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use allclean_engine::{
    DuplicateFile, DuplicateGroup, DuplicatesRequest, TrashTarget, find_duplicates_cancellable,
};
use gpui::Context;

use crate::app::{CleanPlan, Phase, Root};
use crate::i18n::tr;
use crate::settings::ScanGroup;
use crate::tools::places::{self, Place};

/// Smallest file sizes offered.
pub const MIN_SIZES: [u64; 4] = [1_000_000, 10_000_000, 100_000_000, 1_000_000_000];

/// One line of the list: a group's heading or one of its copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Group(usize),
    Copy(usize, usize),
}

pub struct Duplicates {
    pub place: Place,
    pub min_size: u64,
    pub phase: Phase,
    pub progress: String,
    pub groups: Vec<DuplicateGroup>,
    /// More groups were found than the list holds.
    pub truncated: bool,
    pub selected: HashSet<String>,
    searched: Place,
    generation: u64,
    cancel: Option<Arc<AtomicBool>>,
}

impl Default for Duplicates {
    fn default() -> Self {
        Duplicates {
            place: None,
            min_size: MIN_SIZES[1],
            phase: Phase::Idle,
            progress: String::new(),
            groups: Vec::new(),
            truncated: false,
            selected: HashSet::new(),
            searched: None,
            generation: 0,
            cancel: None,
        }
    }
}

impl Duplicates {
    /// Every group heading followed by its copies.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (g, group) in self.groups.iter().enumerate() {
            rows.push(Row::Group(g));
            rows.extend((0..group.files.len()).map(|f| Row::Copy(g, f)));
        }
        rows
    }

    pub fn wasted(&self) -> u64 {
        self.groups.iter().map(|g| g.wasted).sum()
    }

    fn unchosen_in(&self, group: &DuplicateGroup) -> usize {
        group
            .files
            .iter()
            .filter(|f| !self.selected.contains(&f.path))
            .count()
    }

    /// A copy can be ticked unless it is protected or it is the last one left unticked.
    pub fn can_toggle(&self, group: &DuplicateGroup, file: &DuplicateFile) -> bool {
        !file.protected && (self.selected.contains(&file.path) || self.unchosen_in(group) > 1)
    }

    /// Ticks or unticks one copy, never the last one of its group.
    pub fn toggle(&mut self, group: usize, file: usize) {
        let Some(g) = self.groups.get(group) else {
            return;
        };
        let Some(f) = g.files.get(file) else {
            return;
        };
        if !self.can_toggle(g, f) {
            return;
        }
        let path = f.path.clone();
        if !self.selected.remove(&path) {
            self.selected.insert(path);
        }
    }

    /// Ticks every copy of a group except the one to keep, which the engine marks: see
    /// [`keep_rule`]. Protected copies are never ticked.
    pub fn select_copies(&mut self, group: usize) {
        let Some(g) = self.groups.get(group) else {
            return;
        };
        let kept = g.files.iter().position(|f| f.keep).unwrap_or(0);
        let paths: Vec<String> = g
            .files
            .iter()
            .enumerate()
            .filter(|(i, f)| *i != kept && !f.protected)
            .map(|(_, f)| f.path.clone())
            .collect();
        self.selected.remove(&g.files[kept].path);
        self.selected.extend(paths);
    }

    /// Ticks only the extra copies in every group, so each group keeps exactly one file.
    pub fn select_copies_everywhere(&mut self) {
        for group in 0..self.groups.len() {
            self.select_copies(group);
        }
    }

    pub fn group_has_choice(&self, group: usize) -> bool {
        self.groups
            .get(group)
            .is_some_and(|g| g.files.iter().any(|f| self.selected.contains(&f.path)))
    }

    pub fn clear_group(&mut self, group: usize) {
        if let Some(g) = self.groups.get(group) {
            for file in &g.files {
                self.selected.remove(&file.path);
            }
        }
    }

    /// The chosen copies, each with its group's size and the copy that stays.
    fn chosen(&self) -> impl Iterator<Item = (&DuplicateFile, u64, Option<&DuplicateFile>)> {
        self.groups.iter().flat_map(move |g| {
            let stays = staying_copy(g, &self.selected);
            g.files
                .iter()
                .filter(|f| !f.protected && self.selected.contains(&f.path))
                .map(move |f| (f, g.size, stays))
        })
    }

    pub fn chosen_total(&self) -> (usize, u64) {
        self.chosen()
            .fold((0, 0), |(n, s), (_, size, _)| (n + 1, s + size))
    }

    pub fn plan(&self) -> CleanPlan {
        CleanPlan {
            targets: self
                .chosen()
                .map(|(f, size, stays)| {
                    let target = TrashTarget {
                        path: f.path.clone(),
                        // The engine checks this copy is still there before removing.
                        duplicate_of: stays.map(|k| k.path.clone()),
                        ..TrashTarget::default()
                    };
                    (target, size)
                })
                .collect(),
            volumes: places::trash_volumes(&self.searched),
            admin: Vec::new(),
        }
    }

    /// Takes removed copies off; a group with one copy left is no longer a group.
    pub fn forget(&mut self, done: &HashSet<&String>) {
        forget_in(&mut self.groups, &mut self.selected, done);
    }

    /// Shows what a search found, biggest waste first.
    fn show(&mut self, mut groups: Vec<DuplicateGroup>, truncated: bool, searched: Place) {
        groups.sort_by_key(|g| Reverse(g.wasted));
        self.groups = groups;
        self.truncated = truncated;
        self.searched = searched;
        self.phase = Phase::Loaded;
    }
}

/// Takes removed copies off `groups` and `selected`; a group with one copy left is no longer
/// a group. Every group still keeps a copy: when the one to keep went (from another page,
/// say), another takes its place, unticked.
pub fn forget_in(
    groups: &mut Vec<DuplicateGroup>,
    selected: &mut HashSet<String>,
    done: &HashSet<&String>,
) {
    selected.retain(|p| !done.contains(p));
    for group in groups.iter_mut() {
        group.files.retain(|f| !done.contains(&f.path));
        group.wasted = group.size * group.files.len().saturating_sub(1) as u64;
        keep_a_copy(group, selected);
    }
    groups.retain(|g| g.files.len() > 1);
}

/// Makes sure one copy of `group` is marked to keep, and that some copy stays unticked.
fn keep_a_copy(group: &mut DuplicateGroup, selected: &mut HashSet<String>) {
    if !group.files.iter().any(|f| f.keep) {
        let stays = |f: &DuplicateFile| f.protected || !selected.contains(&f.path);
        let new_keep = group.files.iter().position(stays).unwrap_or(0);
        if let Some(file) = group.files.get_mut(new_keep) {
            file.keep = true;
        }
    }
    if staying_copy(group, selected).is_none()
        && let Some(kept) = group.files.iter().find(|f| f.keep)
    {
        selected.remove(&kept.path);
    }
}

/// The copy of `group` that stays after the chosen ones go: the one marked to keep when it
/// stays, or else any copy that does. None when every copy is chosen.
fn staying_copy<'a>(
    group: &'a DuplicateGroup,
    selected: &HashSet<String>,
) -> Option<&'a DuplicateFile> {
    let stays = |f: &&DuplicateFile| f.protected || !selected.contains(&f.path);
    group
        .files
        .iter()
        .filter(stays)
        .find(|f| f.keep)
        .or_else(|| group.files.iter().find(stays))
}

impl Root {
    pub fn set_dupes_place(&mut self, place: Place, cx: &mut Context<Self>) {
        self.dupes.place = place;
        self.search_dupes_again(cx);
    }

    pub fn set_dupes_min(&mut self, size: u64, cx: &mut Context<Self>) {
        self.dupes.min_size = size;
        self.search_dupes_again(cx);
    }

    fn search_dupes_again(&mut self, cx: &mut Context<Self>) {
        if self.dupes.phase == Phase::Idle {
            cx.notify();
        } else {
            self.find_dupes(cx);
        }
    }

    pub fn find_dupes(&mut self, cx: &mut Context<Self>) {
        self.stop_dupes();
        self.dupes.generation += 1;
        let generation = self.dupes.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.dupes.cancel = Some(cancel.clone());
        self.dupes.phase = Phase::Loading;
        self.dupes.progress.clear();
        self.dupes.selected.clear();
        let place = self.dupes.place.clone();
        let request = DuplicatesRequest {
            rules: self.settings.engine_rules(),
            root: place.clone(),
            min_size_bytes: self.dupes.min_size,
            ..DuplicatesRequest::default()
        };
        self.run(
            cx,
            move |progress| {
                find_duplicates_cancellable(&request, &mut |m| progress.set(m), &cancel)
            },
            move |this, message, cx| {
                if this.dupes.generation == generation {
                    this.dupes.progress = message;
                    cx.notify();
                }
            },
            move |this, result, cx| {
                if this.dupes.generation != generation {
                    return;
                }
                let dupes = &mut this.dupes;
                dupes.cancel = None;
                dupes.progress.clear();
                match result {
                    Some(result) if result.cancelled => dupes.phase = Phase::Idle,
                    Some(result) => dupes.show(result.groups, result.truncated, place),
                    None => {
                        dupes.groups.clear();
                        dupes.phase = Phase::Failed;
                    }
                }
                cx.notify();
                this.group_finished(ScanGroup::Duplicates, cx);
            },
        );
        cx.notify();
    }

    /// The page's Cancel. While a scan is searching here, it stops the whole scan.
    pub fn cancel_dupes(&mut self, cx: &mut Context<Self>) {
        if self.dupes.phase != Phase::Loading {
            return;
        }
        if self.deep.running() == Some(ScanGroup::Duplicates) {
            self.cancel_scan(cx);
            return;
        }
        self.abort_dupes();
        cx.notify();
    }

    /// Stops a running search and empties the page, which then waits for a new search.
    pub(crate) fn abort_dupes(&mut self) {
        self.stop_dupes();
        self.dupes.generation += 1;
        self.dupes.progress.clear();
        if self.dupes.phase == Phase::Loading {
            self.dupes.groups.clear();
            self.dupes.phase = Phase::Idle;
        }
    }

    fn stop_dupes(&mut self) {
        if let Some(cancel) = self.dupes.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    pub fn toggle_dupe(&mut self, group: usize, file: usize, cx: &mut Context<Self>) {
        self.dupes.toggle(group, file);
        cx.notify();
    }

    /// Ticks or unticks a whole group, always leaving its suggested copy.
    pub fn toggle_dupe_group(&mut self, group: usize, cx: &mut Context<Self>) {
        if self.dupes.group_has_choice(group) {
            self.dupes.clear_group(group);
        } else {
            self.dupes.select_copies(group);
        }
        cx.notify();
    }

    /// Ticks only the copies (`on`) or clears the whole selection. Nothing is removed here.
    pub fn choose_all_dupes(&mut self, on: bool, cx: &mut Context<Self>) {
        if on {
            self.dupes.select_copies_everywhere();
        } else {
            self.dupes.selected.clear();
        }
        cx.notify();
    }
}

/// Which copy of a group stays when only the copies are ticked, in plain words. It is the
/// engine's rule: a copy that may not be moved, then one outside Downloads, then the oldest
/// by modification date, then the shortest path.
pub fn keep_rule() -> String {
    tr(
        "Fica uma cópia de cada grupo, a marcada como manter: de preferência fora de Downloads e, entre essas, a mais antiga. Nada sai antes de você confirmar.",
        "One copy of each group stays, the one tagged keep: preferably outside Downloads and, among those, the oldest. Nothing goes until you confirm.",
        "Se queda una copia de cada grupo, la marcada como conservar: de preferencia fuera de Descargas y, entre esas, la más antigua. Nada se va hasta que confirmes.",
    )
}

/// "3 copies of 12 MB" in the current language.
pub fn copies_label(copies: usize, size: &str) -> String {
    tr(
        &format!("{copies} cópias de {size}"),
        &format!("{copies} copies of {size}"),
        &format!("{copies} copias de {size}"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy(path: &str, keep: bool) -> DuplicateFile {
        DuplicateFile {
            path: path.into(),
            name: path.into(),
            modified: None,
            protected: false,
            keep,
        }
    }

    fn sample() -> Duplicates {
        Duplicates {
            groups: vec![DuplicateGroup {
                size: 10,
                wasted: 20,
                files: vec![copy("/a", true), copy("/b", false), copy("/c", false)],
            }],
            ..Duplicates::default()
        }
    }

    #[test]
    fn the_last_copy_can_never_be_chosen() {
        let mut dupes = sample();
        dupes.toggle(0, 0);
        dupes.toggle(0, 1);
        dupes.toggle(0, 2);
        assert_eq!(dupes.selected.len(), 2);
        assert!(!dupes.selected.contains("/c"));
    }

    #[test]
    fn selecting_the_copies_leaves_the_kept_one() {
        let mut dupes = sample();
        dupes.selected.insert("/a".into());
        dupes.select_copies(0);
        assert_eq!(dupes.chosen_total(), (2, 20));
        assert!(!dupes.selected.contains("/a"));
    }

    #[test]
    fn selecting_the_copies_everywhere_keeps_one_per_group_and_skips_protected() {
        let mut dupes = sample();
        let mut locked = copy("/locked", false);
        locked.protected = true;
        dupes.groups.push(DuplicateGroup {
            size: 5,
            wasted: 10,
            files: vec![copy("/x", true), locked, copy("/y", false)],
        });
        dupes.select_copies_everywhere();
        let mut chosen: Vec<&str> = dupes.selected.iter().map(String::as_str).collect();
        chosen.sort_unstable();
        assert_eq!(chosen, ["/b", "/c", "/y"]);
        assert_eq!(dupes.chosen_total(), (3, 25));
    }

    /// Large files or the disk map removed the copy to keep: another takes its place,
    /// and the group never goes with every copy ticked.
    #[test]
    fn a_new_copy_is_kept_when_the_kept_one_goes_elsewhere() {
        let mut dupes = sample();
        dupes.select_copies(0);
        let a = "/a".to_string();
        dupes.forget(&[&a].into_iter().collect());
        let group = &dupes.groups[0];
        let kept: Vec<&str> = group
            .files
            .iter()
            .filter(|f| f.keep)
            .map(|f| f.path.as_str())
            .collect();
        assert_eq!(kept.len(), 1);
        assert!(!dupes.selected.contains(kept[0]));
        assert_eq!(dupes.chosen_total(), (1, 10));
        let plan = dupes.plan();
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].0.duplicate_of.as_deref(), Some(kept[0]));
    }

    /// The person kept another copy by hand, and that one went elsewhere.
    #[test]
    fn a_group_never_ends_with_every_copy_ticked() {
        let mut dupes = sample();
        dupes.toggle(0, 0);
        dupes.toggle(0, 1);
        assert_eq!(dupes.selected.len(), 2);
        let c = "/c".to_string();
        dupes.forget(&[&c].into_iter().collect());
        assert_eq!(dupes.chosen_total(), (1, 10));
        let plan = dupes.plan();
        let target = &plan.targets[0].0;
        assert!(target.duplicate_of.is_some());
        assert_ne!(target.duplicate_of.as_deref(), Some(target.path.as_str()));
    }

    #[test]
    fn each_chosen_copy_names_the_one_that_stays() {
        let mut dupes = sample();
        dupes.select_copies(0);
        let plan = dupes.plan();
        assert_eq!(plan.targets.len(), 2);
        assert!(
            plan.targets
                .iter()
                .all(|(t, _)| t.duplicate_of.as_deref() == Some("/a"))
        );
    }

    #[test]
    fn a_group_with_one_copy_left_goes_away() {
        let mut dupes = sample();
        let (b, c) = ("/b".to_string(), "/c".to_string());
        dupes.forget(&[&b].into_iter().collect());
        assert_eq!(dupes.groups[0].wasted, 10);
        dupes.forget(&[&c].into_iter().collect());
        assert!(dupes.groups.is_empty());
    }
}
