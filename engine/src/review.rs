//! Short summaries of what the tools would find, for the "More to review" part of the
//! overview: big files, repeated copies, merged git branches and idle worktrees, and the
//! biggest folders. Only reads.
//!
//! Each summary comes from the same engine function its tool page calls, with the same
//! settings, so the numbers match what the page then shows. Each step has a time budget:
//! a step that runs out of time, or is cancelled, gives no summary rather than a wrong one.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::branches::{self, BranchesRequest, BranchesResult};
use crate::disk_map;
use crate::duplicates;
use crate::l10n::Lang;
use crate::large_files;
use crate::model::{
    DiskMapRequest, DiskNode, DuplicatesRequest, DuplicatesResult, LargeFilesRequest,
    LargeFilesResult, Rule,
};

/// A linked worktree whose last commit is at least this old counts as idle.
pub const IDLE_WORKTREE_DAYS: i64 = 30;
/// Folders named in the biggest folders summary.
const BIGGEST_FOLDERS: usize = 3;
/// How often the budget watcher looks at the clock and the cancel flag.
const WATCH_EVERY: Duration = Duration::from_millis(50);

/// One summary to compute. The interface asks for them one at a time, so each can show up
/// as soon as it is ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReviewStep {
    LargeFiles,
    Duplicates,
    Branches,
    BiggestFolders,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewRequest {
    pub lang: Lang,
    pub rules: Vec<Rule>,
    /// Project folders for the branches summary. Empty means the defaults for this system.
    pub dev_roots: Vec<String>,
    /// The summaries to compute. Empty means all of them.
    pub steps: Vec<ReviewStep>,
    /// The minimum size the large files page searches with.
    pub large_file_min_bytes: u64,
    /// The minimum size the duplicates page searches with.
    pub duplicate_min_bytes: u64,
    /// Seconds each step may take before its summary is left out.
    pub step_budget_secs: u64,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: a different temporary folder.
    pub temp_dir: Option<String>,
}

impl Default for ReviewRequest {
    fn default() -> Self {
        ReviewRequest {
            lang: Lang::En,
            rules: Vec::new(),
            dev_roots: Vec::new(),
            steps: Vec::new(),
            large_file_min_bytes: LargeFilesRequest::default().min_size_bytes,
            duplicate_min_bytes: DuplicatesRequest::default().min_size_bytes,
            step_budget_secs: 45,
            home: None,
            temp_dir: None,
        }
    }
}

/// Large files that may be removed: protected ones are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesSummary {
    pub count: usize,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatesSummary {
    /// Groups of identical files, at most as many as the duplicates page lists.
    pub groups: usize,
    /// Space the extra copies take: everything but one copy of each group.
    pub wasted_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchesSummary {
    /// Branches already merged that the branches page lets you delete.
    pub merged_branches: usize,
    /// Linked worktrees with no uncommitted changes and no commit for [`IDLE_WORKTREE_DAYS`].
    pub idle_worktrees: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSize {
    pub name: String,
    pub path: String,
    pub size: u64,
}

/// Each field is absent when its step was not asked for, ran out of time, or found that its
/// tool can't run here (no git, for instance).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSummary {
    pub large_files: Option<FilesSummary>,
    pub duplicates: Option<DuplicatesSummary>,
    pub branches: Option<BranchesSummary>,
    pub biggest_folders: Option<Vec<FolderSize>>,
    /// True when `cancel` stopped the work. The summaries are all absent then.
    pub cancelled: bool,
}

/// Computes the asked summaries one after another, each within its time budget. Stops
/// soon after `cancel` becomes true.
pub fn review_summary(request: &ReviewRequest, cancel: &AtomicBool) -> ReviewSummary {
    let budget = Duration::from_secs(request.step_budget_secs.max(1));
    let wants = |step: ReviewStep| request.steps.is_empty() || request.steps.contains(&step);
    let mut summary = ReviewSummary::default();
    for step in [
        ReviewStep::Branches,
        ReviewStep::LargeFiles,
        ReviewStep::Duplicates,
        ReviewStep::BiggestFolders,
    ] {
        if !wants(step) {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        match step {
            ReviewStep::Branches => summary.branches = branches_summary(request),
            ReviewStep::LargeFiles => {
                summary.large_files = within_budget(cancel, budget, |stop| {
                    files_summary(&large_files::find_large_files_cancellable(
                        &large_files_request(request),
                        &mut |_| {},
                        stop,
                    ))
                });
            }
            ReviewStep::Duplicates => {
                summary.duplicates = within_budget(cancel, budget, |stop| {
                    duplicates::find_duplicates_cancellable(
                        &duplicates_request(request),
                        &mut |_| {},
                        stop,
                    )
                })
                .filter(|result| !result.cancelled)
                .map(|result| duplicates_summary(&result));
            }
            ReviewStep::BiggestFolders => {
                summary.biggest_folders = within_budget(cancel, budget, |stop| {
                    disk_map::disk_map_cancellable(&disk_map_request(request), &mut |_| {}, stop)
                })
                .filter(|result| !result.cancelled)
                .and_then(|result| result.root)
                .map(|root| biggest_folders(&root));
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return ReviewSummary {
            cancelled: true,
            ..ReviewSummary::default()
        };
    }
    summary
}

/// Runs `work` with a stop flag that turns true when `cancel` does or when `budget` runs out.
/// Returns nothing when the flag turned true before the work ended, since stopped work is
/// incomplete.
fn within_budget<T>(
    cancel: &AtomicBool,
    budget: Duration,
    work: impl FnOnce(&AtomicBool) -> T,
) -> Option<T> {
    let stop = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    let value = thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            while !done.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) || started.elapsed() >= budget {
                    stop.store(true, Ordering::Relaxed);
                    return;
                }
                thread::sleep(WATCH_EVERY);
            }
        });
        let value = work(&stop);
        done.store(true, Ordering::Relaxed);
        value
    });
    (!stop.load(Ordering::Relaxed)).then_some(value)
}

// The requests the tool pages send for the home folder.

/// The list limits the Mac pages use, so the counts match what they show.
const LARGE_FILES_LIMIT: usize = 300;
const DUPLICATE_GROUPS_LIMIT: usize = 500;

fn large_files_request(request: &ReviewRequest) -> LargeFilesRequest {
    LargeFilesRequest {
        lang: request.lang,
        rules: request.rules.clone(),
        min_size_bytes: request.large_file_min_bytes,
        limit: LARGE_FILES_LIMIT,
        home: request.home.clone(),
        root: None,
        min_age_days: None,
    }
}

fn duplicates_request(request: &ReviewRequest) -> DuplicatesRequest {
    DuplicatesRequest {
        rules: request.rules.clone(),
        root: None,
        min_size_bytes: request.duplicate_min_bytes,
        limit: DUPLICATE_GROUPS_LIMIT,
        home: request.home.clone(),
        temp_dir: request.temp_dir.clone(),
    }
}

fn disk_map_request(request: &ReviewRequest) -> DiskMapRequest {
    DiskMapRequest {
        lang: request.lang,
        rules: request.rules.clone(),
        root: None,
        max_depth: 1,
        min_share: 0.0,
        home: request.home.clone(),
        temp_dir: request.temp_dir.clone(),
    }
}

// What each summary counts.

fn files_summary(result: &LargeFilesResult) -> FilesSummary {
    let removable = result.items.iter().filter(|file| !file.protected);
    FilesSummary {
        count: removable.clone().count(),
        bytes: removable.map(|file| file.size).sum(),
    }
}

fn duplicates_summary(result: &DuplicatesResult) -> DuplicatesSummary {
    DuplicatesSummary {
        groups: result.groups.iter().filter(|g| g.files.len() > 1).count(),
        wasted_bytes: result.wasted_bytes,
    }
}

fn branches_summary(request: &ReviewRequest) -> Option<BranchesSummary> {
    let result = branches::list_branches(&BranchesRequest {
        dev_roots: request.dev_roots.clone(),
        rules: request.rules.clone(),
        home: request.home.clone(),
    });
    result.git_available.then(|| count_branches(&result))
}

fn count_branches(result: &BranchesResult) -> BranchesSummary {
    BranchesSummary {
        merged_branches: result.branches.iter().filter(|b| b.can_delete).count(),
        idle_worktrees: result
            .worktrees
            .iter()
            .filter(|w| !w.dirty && !w.prunable)
            .filter(|w| w.age_days.is_some_and(|days| days >= IDLE_WORKTREE_DAYS))
            .count(),
    }
}

/// The biggest real folders right under the root, biggest first.
fn biggest_folders(root: &DiskNode) -> Vec<FolderSize> {
    let mut folders: Vec<&DiskNode> = root
        .children
        .iter()
        .filter(|node| node.is_dir && !node.path.is_empty() && node.size > 0)
        .collect();
    folders.sort_by_key(|node| std::cmp::Reverse(node.size));
    folders
        .into_iter()
        .take(BIGGEST_FOLDERS)
        .map(|node| FolderSize {
            name: node.name.clone(),
            path: node.path.clone(),
            size: node.size,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::branches::{Branch, LinkedWorktree};
    use crate::model::{FileKind, LargeFile, RuleKind};
    use std::fs;
    use std::path::Path;

    fn write(path: &Path, bytes: usize, fill: u8) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![fill; bytes]).unwrap();
    }

    fn sandbox(name: &str) -> std::path::PathBuf {
        let dir = crate::fsutil::real_path(&std::env::temp_dir())
            .join(format!("allclean-review-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn request_for(home: &Path, steps: Vec<ReviewStep>) -> ReviewRequest {
        ReviewRequest {
            steps,
            large_file_min_bytes: 1_000_000,
            duplicate_min_bytes: 100_000,
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(home.join("tmp").to_string_lossy().into_owned()),
            dev_roots: vec![home.join("no-projects").to_string_lossy().into_owned()],
            ..ReviewRequest::default()
        }
    }

    #[test]
    fn summarizes_large_files_duplicates_and_folders_in_the_home_folder() {
        let home = sandbox("all");
        write(&home.join("Movies/film.mov"), 3_000_000, 1);
        write(&home.join("Movies/kept.mov"), 2_000_000, 2);
        write(&home.join("Downloads/photo.jpg"), 200_000, 3);
        write(&home.join("Documents/photo copy.jpg"), 200_000, 3);
        write(&home.join("Documents/photo copy 2.jpg"), 200_000, 3);
        let mut request = request_for(
            &home,
            vec![
                ReviewStep::LargeFiles,
                ReviewStep::Duplicates,
                ReviewStep::BiggestFolders,
            ],
        );
        request.rules = vec![Rule {
            kind: RuleKind::Path,
            value: home.join("Movies/kept.mov").to_string_lossy().into_owned(),
            note: String::new(),
        }];

        let summary = review_summary(&request, &AtomicBool::new(false));
        assert!(!summary.cancelled);
        let large = summary.large_files.unwrap();
        assert_eq!(large.count, 1, "the protected file is left out");
        assert!(large.bytes >= 3_000_000);
        let duplicates = summary.duplicates.unwrap();
        assert_eq!(duplicates.groups, 1);
        assert!(duplicates.wasted_bytes >= 400_000);
        let folders = summary.biggest_folders.unwrap();
        assert_eq!(folders[0].name, "Movies");
        assert!(folders.len() <= BIGGEST_FOLDERS);
        assert!(summary.branches.is_none(), "branches were not asked for");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_cancelled_review_gives_no_summaries() {
        let home = sandbox("cancel");
        write(&home.join("Movies/film.mov"), 3_000_000, 1);
        let summary = review_summary(&request_for(&home, Vec::new()), &AtomicBool::new(true));
        assert!(summary.cancelled);
        assert_eq!(
            summary,
            ReviewSummary {
                cancelled: true,
                ..ReviewSummary::default()
            }
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn work_that_outlives_its_budget_is_left_out() {
        let never = AtomicBool::new(false);
        let slow = within_budget(&never, Duration::from_millis(60), |stop| {
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            "partial"
        });
        assert_eq!(slow, None);
        let quick = within_budget(&never, Duration::from_secs(30), |_| 7);
        assert_eq!(quick, Some(7));
    }

    #[test]
    fn the_cancel_flag_reaches_work_in_progress() {
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(30));
                cancel.store(true, Ordering::Relaxed);
            });
            within_budget(&cancel, Duration::from_secs(30), |stop| {
                while !stop.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(5));
                }
            })
        });
        assert_eq!(result, None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn counts_only_what_the_pages_let_you_remove() {
        let file = |size: u64, protected: bool| LargeFile {
            path: format!("/x/{size}"),
            name: size.to_string(),
            size,
            modified: None,
            age_days: 0,
            kind: FileKind::Other,
            protected,
        };
        let files = LargeFilesResult {
            items: vec![file(5, false), file(7, true), file(11, false)],
        };
        assert_eq!(
            files_summary(&files),
            FilesSummary {
                count: 2,
                bytes: 16
            }
        );

        let branch = |name: &str, can_delete: bool| Branch {
            repo: "/r".into(),
            name: name.into(),
            last_commit: None,
            author_date: None,
            subject: String::new(),
            age_days: 100,
            is_current: false,
            checked_out: false,
            worktree: None,
            default_branch: Some("main".into()),
            merged: can_delete,
            upstream: None,
            upstream_gone: false,
            ahead: None,
            behind: None,
            can_delete,
        };
        let worktree = |path: &str, age: Option<i64>, dirty: bool, prunable: bool| LinkedWorktree {
            repo: "/r".into(),
            path: path.into(),
            branch: None,
            last_commit: None,
            age_days: age,
            dirty,
            prunable,
        };
        let result = BranchesResult {
            branches: vec![branch("done", true), branch("wip", false)],
            worktrees: vec![
                worktree("/idle", Some(IDLE_WORKTREE_DAYS), false, false),
                worktree("/fresh", Some(2), false, false),
                worktree("/dirty", Some(90), true, false),
                worktree("/gone", Some(90), false, true),
                worktree("/unknown", None, false, false),
            ],
            git_available: true,
        };
        assert_eq!(
            count_branches(&result),
            BranchesSummary {
                merged_branches: 1,
                idle_worktrees: 1
            }
        );
    }

    #[test]
    fn biggest_folders_skip_files_and_the_other_node() {
        let node = |name: &str, path: &str, size: u64, is_dir: bool| DiskNode {
            name: name.into(),
            path: path.into(),
            size,
            is_dir,
            protected: false,
            children: Vec::new(),
            other_count: None,
        };
        let mut root = node("home", "/h", 100, true);
        root.children = vec![
            node("big.iso", "/h/big.iso", 90, false),
            node("Other", "", 80, true),
            node("Movies", "/h/Movies", 40, true),
            node("Music", "/h/Music", 10, true),
            node("Documents", "/h/Documents", 30, true),
            node("Pictures", "/h/Pictures", 20, true),
        ];
        let names: Vec<String> = biggest_folders(&root).into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Movies", "Documents", "Pictures"]);
    }
}
