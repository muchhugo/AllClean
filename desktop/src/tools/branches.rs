//! The branches and worktrees tool: linked worktrees and local branches of the repositories
//! in the project folders. Worktrees go to the Trash like any folder; branches are deleted
//! with `git branch -d`, which only takes merged ones, and never go to the Trash. Branches
//! merged with squash can be chosen one by one, and the question before deleting names them.

use std::collections::HashSet;

use allclean_engine::TrashTarget;
use allclean_engine::branches::{
    Branch, BranchTarget, BranchesRequest, DeleteBranchesRequest, LinkedWorktree, delete_branches,
    list_branches,
};
use gpui::Context;

use crate::app::{CleanPlan, Phase, Root, trash_name_en, trash_name_es};
use crate::i18n::tr;
use crate::settings::ScanGroup;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Worktrees,
    Branches,
}

/// A branch git would not delete, with what it said.
pub struct Refusal {
    pub name: String,
    pub message: String,
}

#[derive(Default)]
pub struct Branches {
    pub phase: Phase,
    pub tab: Tab,
    pub git_available: bool,
    pub worktrees: Vec<LinkedWorktree>,
    pub branches: Vec<Branch>,
    /// Worktree paths chosen.
    pub chosen_worktrees: HashSet<String>,
    /// Chosen branches, by repo and name.
    pub chosen_branches: HashSet<(String, String)>,
    /// Worktrees with changes not in a commit can be chosen too.
    pub include_dirty: bool,
    pub deleting: bool,
    pub refusals: Vec<Refusal>,
    generation: u64,
}

/// The branch can be chosen: merged, or squash merged (which the question then names).
pub fn can_choose_branch(branch: &Branch) -> bool {
    branch.can_delete || branch.can_delete_if_confirmed
}

impl Branches {
    pub fn can_choose_worktree(&self, worktree: &LinkedWorktree) -> bool {
        !worktree.dirty || self.include_dirty
    }

    pub fn chosen_worktrees(&self) -> impl Iterator<Item = &LinkedWorktree> {
        self.worktrees
            .iter()
            .filter(|w| self.can_choose_worktree(w) && self.chosen_worktrees.contains(&w.path))
    }

    pub fn chosen_branches(&self) -> impl Iterator<Item = &Branch> {
        self.branches.iter().filter(|b| {
            can_choose_branch(b)
                && self
                    .chosen_branches
                    .contains(&(b.repo.clone(), b.name.clone()))
        })
    }

    /// Branches already merged, the ones git deletes without a second look.
    pub fn merged_count(&self) -> usize {
        self.branches.iter().filter(|b| b.can_delete).count()
    }

    /// How many chosen branches were merged with squash, so git can't check them itself.
    pub fn chosen_squashed(&self) -> usize {
        self.chosen_branches()
            .filter(|b| !b.can_delete && b.can_delete_if_confirmed)
            .count()
    }

    pub fn is_branch_chosen(&self, branch: &Branch) -> bool {
        self.chosen_branches
            .contains(&(branch.repo.clone(), branch.name.clone()))
    }

    /// The chosen worktrees as folders for the Trash. Each one names its repo, so git
    /// forgets the worktree once the folder is gone.
    pub fn plan(&self) -> CleanPlan {
        CleanPlan {
            targets: self
                .chosen_worktrees()
                .map(|w| {
                    let target = TrashTarget {
                        path: w.path.clone(),
                        git_repo: Some(w.repo.clone()),
                        changes_accepted: w.dirty,
                        ..TrashTarget::default()
                    };
                    (target, 0)
                })
                .collect(),
            volumes: Vec::new(),
            admin: Vec::new(),
        }
    }

    /// How many chosen worktrees have changes not in a commit.
    pub fn chosen_dirty(&self) -> usize {
        self.chosen_worktrees().filter(|w| w.dirty).count()
    }

    pub fn forget(&mut self, done: &HashSet<&String>) {
        self.worktrees.retain(|w| !done.contains(&w.path));
        self.chosen_worktrees.retain(|p| !done.contains(p));
    }

    /// Branches that can go first, then the oldest.
    fn sort(&mut self) {
        self.branches.sort_by(|a, b| {
            b.can_delete
                .cmp(&a.can_delete)
                .then(b.can_delete_if_confirmed.cmp(&a.can_delete_if_confirmed))
                .then(b.age_days.cmp(&a.age_days))
                .then(a.name.cmp(&b.name))
        });
        self.worktrees.sort_by(|a, b| {
            b.age_days
                .unwrap_or(0)
                .cmp(&a.age_days.unwrap_or(0))
                .then(a.path.cmp(&b.path))
        });
    }
}

/// The last part of a path, for naming a repo or a worktree.
pub fn folder_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_string()
}

impl Root {
    /// Lists worktrees and branches again, off the UI thread.
    pub fn load_branches(&mut self, cx: &mut Context<Self>) {
        self.branches.generation += 1;
        let generation = self.branches.generation;
        if self.branches.phase != Phase::Loaded {
            self.branches.phase = Phase::Loading;
        }
        let request = BranchesRequest {
            dev_roots: self.settings.dev_roots.clone(),
            rules: self.settings.engine_rules(),
            home: None,
        };
        self.run(
            cx,
            move |_| list_branches(&request),
            |_, _, _| {},
            move |this, result, cx| {
                let state = &mut this.branches;
                if state.generation != generation {
                    return;
                }
                match result {
                    Some(result) => {
                        state.git_available = result.git_available;
                        state.worktrees = result.worktrees;
                        state.branches = result.branches;
                        state.sort();
                        let paths: HashSet<&String> =
                            state.worktrees.iter().map(|w| &w.path).collect();
                        state.chosen_worktrees.retain(|p| paths.contains(p));
                        let names: HashSet<(String, String)> = state
                            .branches
                            .iter()
                            .filter(|b| can_choose_branch(b))
                            .map(|b| (b.repo.clone(), b.name.clone()))
                            .collect();
                        state.chosen_branches.retain(|k| names.contains(k));
                        state.phase = Phase::Loaded;
                    }
                    None => state.phase = Phase::Failed,
                }
                cx.notify();
                this.group_finished(ScanGroup::Branches, cx);
            },
        );
        cx.notify();
    }

    /// Ignores a listing still running. A list already on screen stays.
    pub(crate) fn abort_branches(&mut self) {
        self.branches.generation += 1;
        if self.branches.phase == Phase::Loading {
            self.branches.phase = Phase::Idle;
        }
    }

    pub fn set_branches_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.branches.tab = tab;
        cx.notify();
    }

    pub fn set_include_dirty(&mut self, on: bool, cx: &mut Context<Self>) {
        self.branches.include_dirty = on;
        cx.notify();
    }

    pub fn set_worktree_chosen(&mut self, path: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.branches.chosen_worktrees.insert(path.to_string());
        } else {
            self.branches.chosen_worktrees.remove(path);
        }
        cx.notify();
    }

    pub fn set_branch_chosen(&mut self, repo: &str, name: &str, on: bool, cx: &mut Context<Self>) {
        let key = (repo.to_string(), name.to_string());
        if on {
            self.branches.chosen_branches.insert(key);
        } else {
            self.branches.chosen_branches.remove(&key);
        }
        cx.notify();
    }

    pub fn dismiss_refusals(&mut self, cx: &mut Context<Self>) {
        self.branches.refusals.clear();
        cx.notify();
    }

    /// Deletes the chosen branches. Only called after the person confirmed.
    pub(crate) fn delete_chosen_branches(&mut self, cx: &mut Context<Self>) {
        let targets: Vec<BranchTarget> = self
            .branches
            .chosen_branches()
            .map(|b| BranchTarget {
                repo: b.repo.clone(),
                name: b.name.clone(),
                // Only called after the question, which names the squash merged ones.
                squash_confirmed: !b.can_delete && b.can_delete_if_confirmed,
            })
            .collect();
        if targets.is_empty() || self.branches.deleting {
            return;
        }
        self.branches.deleting = true;
        self.branches.refusals.clear();
        let asked = targets.len();
        let request = DeleteBranchesRequest {
            branches: targets,
            dev_roots: self.settings.dev_roots.clone(),
            rules: self.settings.engine_rules(),
            home: None,
        };
        self.run(
            cx,
            move |_| delete_branches(&request),
            |_, _, _| {},
            move |this, result, cx| {
                this.branches.deleting = false;
                let deleted = match result {
                    Some(result) => {
                        for done in result.results.iter().filter(|r| r.deleted) {
                            this.branches
                                .chosen_branches
                                .remove(&(done.repo.clone(), done.name.clone()));
                        }
                        this.branches.refusals = result
                            .results
                            .iter()
                            .filter(|r| !r.deleted)
                            .map(|r| Refusal {
                                name: r.name.clone(),
                                message: r.message.clone().unwrap_or_default(),
                            })
                            .collect();
                        result.results.iter().filter(|r| r.deleted).count()
                    }
                    None => 0,
                };
                this.show_toast(deleted_message(deleted, asked - deleted), cx);
                this.load_branches(cx);
            },
        );
        cx.notify();
    }
}

/// The toast after deleting branches.
fn deleted_message(deleted: usize, left: usize) -> String {
    if deleted == 0 {
        return tr(
            "O git não apagou nenhuma branch.",
            "git didn't delete any branch.",
            "git no borró ninguna rama.",
        );
    }
    let mut message = if deleted == 1 {
        tr("1 branch apagada.", "1 branch deleted.", "1 rama borrada.")
    } else {
        tr(
            &format!("{deleted} branches apagadas."),
            &format!("{deleted} branches deleted."),
            &format!("{deleted} ramas borradas."),
        )
    };
    if left > 0 {
        message.push(' ');
        message.push_str(&tr(
            &format!("O git recusou {left}."),
            &format!("git refused {left}."),
            &format!("git rechazó {left}."),
        ));
    }
    message
}

/// The toast after moving worktrees: they have no size, so it counts them.
pub fn worktrees_message(moved: usize, left: usize, permanent: bool) -> String {
    let mut message = match (permanent, moved == 1) {
        (false, true) => tr(
            "1 worktree foi para a Lixeira.",
            &format!("1 worktree moved to the {}.", trash_name_en()),
            &format!("1 worktree se movió a la {}.", trash_name_es()),
        ),
        (false, false) => tr(
            &format!("{moved} worktrees foram para a Lixeira."),
            &format!("{moved} worktrees moved to the {}.", trash_name_en()),
            &format!("{moved} worktrees se movieron a la {}.", trash_name_es()),
        ),
        (true, true) => tr(
            "1 worktree apagado para sempre.",
            "1 worktree deleted forever.",
            "1 worktree borrado para siempre.",
        ),
        (true, false) => tr(
            &format!("{moved} worktrees apagados para sempre."),
            &format!("{moved} worktrees deleted forever."),
            &format!("{moved} worktrees borrados para siempre."),
        ),
    };
    if left == 1 {
        message.push(' ');
        message.push_str(&tr(
            "1 ficou onde estava.",
            "1 stayed where it was.",
            "1 se quedó donde estaba.",
        ));
    } else if left > 1 {
        message.push(' ');
        message.push_str(&tr(
            &format!("{left} ficaram onde estavam."),
            &format!("{left} stayed where they were."),
            &format!("{left} se quedaron donde estaban."),
        ));
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    fn worktree(path: &str, dirty: bool) -> LinkedWorktree {
        LinkedWorktree {
            repo: "/r".into(),
            path: path.into(),
            branch: None,
            last_commit: None,
            age_days: None,
            dirty,
            prunable: false,
        }
    }

    #[test]
    fn dirty_worktrees_need_the_extra_tick() {
        let mut state = Branches {
            worktrees: vec![worktree("/a", false), worktree("/b", true)],
            chosen_worktrees: ["/a", "/b"].iter().map(|s| s.to_string()).collect(),
            ..Branches::default()
        };
        assert_eq!(state.plan().count(), 1);
        state.include_dirty = true;
        assert_eq!(state.plan().count(), 2);
        assert_eq!(state.chosen_dirty(), 1);
        assert!(
            state
                .plan()
                .targets
                .iter()
                .all(|(t, _)| t.git_repo.as_deref() == Some("/r"))
        );
        // Only the worktree shown with changes goes out with them accepted, so the engine
        // still refuses one that got changes after the list was made.
        let accepted: Vec<(String, bool)> = state
            .plan()
            .targets
            .iter()
            .map(|(t, _)| (t.path.clone(), t.changes_accepted))
            .collect();
        assert!(accepted.contains(&("/a".to_string(), false)));
        assert!(accepted.contains(&("/b".to_string(), true)));
    }

    #[test]
    fn folder_name_is_the_last_part() {
        assert_eq!(folder_name("/home/a/site-ia"), "site-ia");
        assert_eq!(folder_name("C:\\code\\site\\"), "site");
    }

    #[test]
    fn deleted_message_says_when_nothing_went() {
        assert!(!deleted_message(0, 2).contains('0'));
        assert!(deleted_message(2, 1).contains('2'));
    }

    #[test]
    fn worktree_message_counts() {
        assert!(worktrees_message(3, 0, false).contains('3'));
        assert!(worktrees_message(2, 1, true) != worktrees_message(2, 1, false));
        let one_left = worktrees_message(2, 1, false);
        for plural in ["1 ficaram", "1 stayed where they", "1 se quedaron"] {
            assert!(!one_left.contains(plural), "{one_left}");
        }
    }
}
