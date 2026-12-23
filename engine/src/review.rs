//! What a full analysis adds to the quick scan: big files, repeated copies, merged git
//! branches and idle worktrees, and the biggest folders, in the home folder. Only reads.
//!
//! [`review_findings`] gives the full lists, for an interface that shows them on its pages;
//! [`review_summary`] gives short counts of the same lists. Each comes from the same engine
//! function its tool page calls, with the same settings, so the numbers match what the page
//! shows. Each step has a time budget: a step that runs out of time, or is cancelled, gives
//! nothing rather than a partial list.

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

/// One part of the review. The interface may ask for them one at a time, so each can show
/// up as soon as it is ready.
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
    /// Where the large files page looks: the root of another disk the person chose there.
    /// None is the home folder.
    pub large_files_root: Option<String>,
    /// Where the duplicates page looks, the same way.
    pub duplicates_root: Option<String>,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: a different temporary folder.
    pub temp_dir: Option<String>,
}

impl ReviewRequest {
    fn wants(&self, step: ReviewStep) -> bool {
        self.steps.is_empty() || self.steps.contains(&step)
    }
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
            large_files_root: None,
            duplicates_root: None,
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

/// The full lists behind the large files, duplicates and branches summaries, for an
/// interface that shows them as they are: a full analysis fills those pages with them, so
/// opening a page shows what the analysis found without searching again.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewFindings {
    /// Large files in the home folder, protected ones included and marked, as the page lists them.
    pub large_files: Option<LargeFilesResult>,
    pub duplicates: Option<DuplicatesResult>,
    /// Present even when git is missing, with `git_available` false, so the page can say so.
    pub branches: Option<BranchesResult>,
    /// Steps that ran out of their time budget. Their lists are absent.
    pub timed_out: Vec<ReviewStep>,
    /// True when `cancel` stopped the work. The lists are all absent then.
    pub cancelled: bool,
}

/// Finds the asked lists one after another, each within its time budget, reporting the
/// place being read through `progress`. Stops soon after `cancel` becomes true. The biggest
/// folders step has no list and is skipped here.
pub fn review_findings(
    request: &ReviewRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> ReviewFindings {
    let budget = Duration::from_secs(request.step_budget_secs.max(1));
    let mut findings = ReviewFindings::default();
    for step in [
        ReviewStep::Branches,
        ReviewStep::LargeFiles,
        ReviewStep::Duplicates,
    ] {
        if !request.wants(step) {
            continue;
        }
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let finished = match step {
            ReviewStep::Branches => {
                findings.branches = Some(list_branches(request));
                true
            }
            ReviewStep::LargeFiles => {
                findings.large_files = within_budget(cancel, budget, |stop| {
                    large_files::find_large_files_cancellable(
                        &large_files_request(request),
                        progress,
                        stop,
                    )
                });
                findings.large_files.is_some()
            }
            ReviewStep::Duplicates => {
                findings.duplicates = within_budget(cancel, budget, |stop| {
                    duplicates::find_duplicates_cancellable(
                        &duplicates_request(request),
                        progress,
                        stop,
                    )
                })
                .filter(|result| !result.cancelled);
                findings.duplicates.is_some()
            }
            ReviewStep::BiggestFolders => true,
        };
        if !finished && !cancel.load(Ordering::Relaxed) {
            findings.timed_out.push(step);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return ReviewFindings {
            cancelled: true,
            ..ReviewFindings::default()
        };
    }
    findings
}

/// Computes the asked summaries one after another, each within its time budget. Stops
/// soon after `cancel` becomes true.
pub fn review_summary(request: &ReviewRequest, cancel: &AtomicBool) -> ReviewSummary {
    let cancelled = || ReviewSummary {
        cancelled: true,
        ..ReviewSummary::default()
    };
    let findings = review_findings(request, &mut |_| {}, cancel);
    if findings.cancelled {
        return cancelled();
    }
    let mut summary = ReviewSummary {
        large_files: findings.large_files.as_ref().map(files_summary),
        duplicates: findings.duplicates.as_ref().map(duplicates_summary),
        branches: findings
            .branches
            .as_ref()
            .filter(|result| result.git_available)
            .map(count_branches),
        ..ReviewSummary::default()
    };
    if request.wants(ReviewStep::BiggestFolders) {
        let budget = Duration::from_secs(request.step_budget_secs.max(1));
        summary.biggest_folders = within_budget(cancel, budget, |stop| {
            disk_map::disk_map_cancellable(&disk_map_request(request), &mut |_| {}, stop)
        })
        .filter(|result| !result.cancelled)
        .and_then(|result| result.root)
        .map(|root| biggest_folders(&root));
        if cancel.load(Ordering::Relaxed) {
            return cancelled();
        }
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
        root: request.large_files_root.clone(),
        min_age_days: None,
    }
}

fn duplicates_request(request: &ReviewRequest) -> DuplicatesRequest {
    DuplicatesRequest {
        rules: request.rules.clone(),
        root: request.duplicates_root.clone(),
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

fn list_branches(request: &ReviewRequest) -> BranchesResult {
    branches::list_branches(&BranchesRequest {
        dev_roots: request.dev_roots.clone(),
        rules: request.rules.clone(),
        home: request.home.clone(),
    })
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
    fn findings_hold_the_lists_the_summary_counts() {
        let home = sandbox("findings");
        write(&home.join("Movies/film.mov"), 3_000_000, 1);
        write(&home.join("Movies/kept.mov"), 2_000_000, 2);
        write(&home.join("Downloads/photo.jpg"), 200_000, 3);
        write(&home.join("Documents/photo copy.jpg"), 200_000, 3);
        let mut request = request_for(&home, Vec::new());
        request.rules = vec![Rule {
            kind: RuleKind::Path,
            value: home.join("Movies/kept.mov").to_string_lossy().into_owned(),
            note: String::new(),
        }];

        let findings = review_findings(&request, &mut |_| {}, &AtomicBool::new(false));
        assert!(!findings.cancelled);
        assert!(findings.timed_out.is_empty());
        let large = findings.large_files.as_ref().unwrap();
        assert_eq!(
            large.items.len(),
            2,
            "the page lists protected files too, with a lock"
        );
        assert_eq!(large.items.iter().filter(|f| f.protected).count(), 1);
        let duplicates = findings.duplicates.as_ref().unwrap();
        assert_eq!(duplicates.groups.len(), 1);
        assert!(
            findings.branches.is_some(),
            "branches come back even with no repositories"
        );

        let summary = review_summary(&request, &AtomicBool::new(false));
        assert_eq!(summary.large_files, Some(files_summary(large)));
        assert_eq!(summary.duplicates, Some(duplicates_summary(duplicates)));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn findings_look_where_each_page_looks() {
        let home = sandbox("findings-root");
        write(&home.join("Movies/film.mov"), 3_000_000, 1);
        write(&home.join("Downloads/photo.jpg"), 200_000, 3);
        write(&home.join("Documents/photo copy.jpg"), 200_000, 3);
        let mut request = request_for(&home, vec![ReviewStep::LargeFiles, ReviewStep::Duplicates]);
        let found = |request: &ReviewRequest| {
            let findings = review_findings(request, &mut |_| {}, &AtomicBool::new(false));
            let large = findings.large_files.map_or(0, |r| r.items.len());
            let copies = findings.duplicates.map_or(0, |r| r.groups.len());
            (large, copies)
        };
        assert_eq!(found(&request), (1, 1));
        // A folder that is neither the home folder nor a disk is refused by both searches,
        // which shows each one looked at the root it was given instead of the home folder.
        let elsewhere = Some(home.join("Movies").to_string_lossy().into_owned());
        request.large_files_root = elsewhere.clone();
        request.duplicates_root = elsewhere;
        assert_eq!(found(&request), (0, 0));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn findings_skip_steps_not_asked_for() {
        let home = sandbox("findings-steps");
        write(&home.join("Movies/film.mov"), 3_000_000, 1);
        let request = request_for(&home, vec![ReviewStep::LargeFiles]);
        let findings = review_findings(&request, &mut |_| {}, &AtomicBool::new(false));
        assert!(findings.large_files.is_some());
        assert!(findings.duplicates.is_none());
        assert!(findings.branches.is_none());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn cancelled_findings_hold_no_lists() {
        let home = sandbox("findings-cancel");
        write(&home.join("Movies/film.mov"), 3_000_000, 1);
        let findings = review_findings(
            &request_for(&home, Vec::new()),
            &mut |_| {},
            &AtomicBool::new(true),
        );
        assert!(findings.cancelled);
        assert!(findings.large_files.is_none() && findings.duplicates.is_none());
        assert!(findings.branches.is_none() && findings.timed_out.is_empty());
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
            squash_merged: false,
            can_delete_if_confirmed: false,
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
