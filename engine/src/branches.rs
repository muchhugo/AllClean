//! Old git branches and worktrees in the project folders, and deleting branches that are
//! already merged.
//!
//! A merged branch is deleted with `git branch -d`, so git itself refuses anything that is
//! not merged. Before that, each branch is checked again against a fresh listing: merged
//! into the repo's default branch, not the current branch, not checked out in any worktree,
//! and not the default branch itself.
//!
//! A branch merged with GitHub's "Squash and merge" (or a rebase merge) has none of its
//! commits in the default branch, so git calls it unmerged. It is told apart when its
//! remote branch is gone and every change in it is already in the default branch. Such a
//! branch is only deleted (with `git branch -D`) when the person confirmed it, and only
//! after the same check runs again right before. A deleted branch does not go to the
//! Trash; its commits stay reachable only through git's reflog for a while.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::catalog;
use crate::fsutil::{self, children, is_real_dir};
use crate::git;
use crate::model::Rule;
use crate::options::Exclusions;

/// How deep to look for repositories inside each project folder, as the scan does.
const SEARCH_DEPTH: u32 = 4;
/// Branch names that are a repo's main line, never offered even when merged.
const MAIN_LINES: &[&str] = &["main", "master", "develop", "development", "dev", "trunk"];
/// Names tried for the default branch when `origin/HEAD` is not set, after the repo's
/// `init.defaultBranch`.
const DEFAULT_NAMES: &[&str] = &["main", "master", "develop", "trunk"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BranchesRequest {
    /// Folders where projects live. Empty means the defaults for this system.
    pub dev_roots: Vec<String>,
    /// The "never delete" list: repositories inside it are not looked at.
    pub rules: Vec<Rule>,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    pub repo: String,
    pub name: String,
    /// Date of its last commit, in seconds since 1970.
    pub last_commit: Option<f64>,
    pub author_date: Option<f64>,
    pub subject: String,
    /// Days since its last commit.
    pub age_days: i64,
    /// HEAD of the repo's main folder.
    pub is_current: bool,
    /// Checked out in the main folder or in any worktree.
    pub checked_out: bool,
    /// The worktree it is checked out in, when it is not the main folder.
    pub worktree: Option<String>,
    /// The branch it is compared with, like "origin/main". None when the repo has none.
    pub default_branch: Option<String>,
    /// Everything in it is already in the default branch.
    pub merged: bool,
    pub upstream: Option<String>,
    /// It had an upstream branch that no longer exists on the remote.
    pub upstream_gone: bool,
    /// Commits only in this branch, compared with the default branch.
    pub ahead: Option<u32>,
    /// Commits only in the default branch.
    pub behind: Option<u32>,
    /// Merged, not current, not checked out anywhere and not a main line.
    pub can_delete: bool,
    /// Merged with "Squash and merge" or a rebase: its remote branch is gone and every
    /// change in it is already in the default branch, though its commits are not.
    #[serde(default)]
    pub squash_merged: bool,
    /// Squash merged, not current, not checked out anywhere and not a main line: it can be
    /// deleted once the person confirms it, because git can't check it by itself.
    #[serde(default)]
    pub can_delete_if_confirmed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedWorktree {
    pub repo: String,
    pub path: String,
    pub branch: Option<String>,
    pub last_commit: Option<f64>,
    pub age_days: Option<i64>,
    /// Has work that would be lost with its folder: changes not in a commit, files git
    /// ignores, or commits no branch holds. Also true when it is locked, or git could not tell.
    pub dirty: bool,
    /// Its folder is gone; `git worktree prune` would forget it.
    pub prunable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchesResult {
    pub branches: Vec<Branch>,
    pub worktrees: Vec<LinkedWorktree>,
    /// False when no git program was found; both lists are empty then.
    pub git_available: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BranchTarget {
    pub repo: String,
    pub name: String,
    /// The person confirmed deleting this branch though git calls it unmerged, because it
    /// was squash merged. Without it such a branch is refused.
    pub squash_confirmed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeleteBranchesRequest {
    pub branches: Vec<BranchTarget>,
    pub dev_roots: Vec<String>,
    pub rules: Vec<Rule>,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDeletion {
    pub repo: String,
    pub name: String,
    pub deleted: bool,
    /// What git said, or why the engine would not ask it.
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteBranchesResult {
    pub results: Vec<BranchDeletion>,
}

/// Lists local branches and linked worktrees of every repo in the project folders.
pub fn list_branches(request: &BranchesRequest) -> BranchesResult {
    if !git::is_available() {
        return BranchesResult::default();
    }
    let now = SystemTime::now();
    let mut result = BranchesResult {
        git_available: true,
        ..BranchesResult::default()
    };
    for repo in find_repos(&request.dev_roots, &request.rules, request.home.as_deref()) {
        let worktrees = git::worktrees(&repo);
        result
            .branches
            .extend(repo_branches(&repo, &worktrees, now));
        result
            .worktrees
            .extend(linked_worktrees(&repo, &worktrees, now));
    }
    result
}

/// Deletes merged branches with `git branch -d`, and confirmed squash merged ones with
/// `git branch -D`, each checked against a fresh listing first.
pub fn delete_branches(request: &DeleteBranchesRequest) -> DeleteBranchesResult {
    let repos = find_repos(&request.dev_roots, &request.rules, request.home.as_deref());
    let now = SystemTime::now();
    let mut fresh: HashMap<PathBuf, Vec<Branch>> = HashMap::new();
    let results = request
        .branches
        .iter()
        .map(|target| {
            let outcome = check_and_delete(target, &repos, &mut fresh, now);
            BranchDeletion {
                repo: target.repo.clone(),
                name: target.name.clone(),
                deleted: outcome.is_ok(),
                message: match outcome {
                    Ok(said) if said.is_empty() => None,
                    Ok(said) => Some(said),
                    Err(why) => Some(why),
                },
            }
        })
        .collect();
    DeleteBranchesResult { results }
}

fn check_and_delete(
    target: &BranchTarget,
    repos: &[PathBuf],
    fresh: &mut HashMap<PathBuf, Vec<Branch>>,
    now: SystemTime,
) -> Result<String, String> {
    if !git::is_available() {
        return Err("git was not found".into());
    }
    if !git::is_safe_branch_name(&target.name) {
        return Err("not a valid branch name".into());
    }
    let wanted = fsutil::real_path(Path::new(&target.repo));
    let repo = repos
        .iter()
        .find(|r| fsutil::real_path(r) == wanted)
        .ok_or("not a repository in the project folders")?;
    let branches = fresh.entry(repo.clone()).or_insert_with(|| {
        let worktrees = git::worktrees(repo);
        repo_branches(repo, &worktrees, now)
    });
    let branch = branches
        .iter()
        .find(|b| b.name == target.name)
        .ok_or("no such branch")?;
    let flag = if branch.can_delete {
        "-d"
    } else if branch.can_delete_if_confirmed && target.squash_confirmed {
        // The listing may be a while old by now: look again right before deleting, since
        // git's `-D` checks nothing.
        let still = default_ref(repo).is_some_and(|d| is_squash_merged(repo, &d, &target.name));
        if !still {
            return Err("its changes are no longer all in the default branch".into());
        }
        "-D"
    } else {
        return Err(refusal(branch, target.squash_confirmed).into());
    };
    let said = git::change_in(repo, &["branch", flag, "--", &target.name])?;
    branches.retain(|b| b.name != target.name);
    Ok(said)
}

fn refusal(branch: &Branch, squash_confirmed: bool) -> &'static str {
    if branch.can_delete_if_confirmed && !squash_confirmed {
        "it was merged with squash, so deleting it must be confirmed"
    } else if branch.is_current {
        "it is the current branch"
    } else if branch.checked_out {
        "it is checked out in a worktree"
    } else if !branch.merged {
        "it is not merged into the default branch"
    } else {
        "it is the repository's main line"
    }
}

/// Repositories (folders with a real `.git` folder) inside the project folders.
fn find_repos(dev_roots: &[String], rules: &[Rule], home: Option<&str>) -> Vec<PathBuf> {
    let home = home.map(PathBuf::from).unwrap_or_else(fsutil::home);
    let exclusions = Exclusions::new(rules, &home);
    let raw = if dev_roots.is_empty() {
        catalog::default_dev_roots()
    } else {
        dev_roots.to_vec()
    };
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut repos = Vec::new();
    for root in raw.iter().map(|r| fsutil::expand(r, &home)) {
        if is_real_dir(&root) && seen.insert(fsutil::real_path(&root)) {
            walk(&root, SEARCH_DEPTH, &exclusions, &mut repos);
        }
    }
    let mut unique: HashSet<PathBuf> = HashSet::new();
    repos.retain(|r| unique.insert(fsutil::real_path(r)));
    repos
}

fn walk(dir: &Path, depth: u32, exclusions: &Exclusions, repos: &mut Vec<PathBuf>) {
    if exclusions.is_inside_excluded(dir) {
        return;
    }
    let list = children(dir);
    if list
        .iter()
        .any(|c| fsutil::file_name(c) == ".git" && is_real_dir(c))
    {
        repos.push(dir.to_path_buf());
    }
    if depth == 0 {
        return;
    }
    for child in list.iter().filter(|c| is_real_dir(c)) {
        let name = fsutil::file_name(child);
        let hidden = name.starts_with('.') && name != ".claude" && name != ".worktrees";
        let skipped = name == "node_modules"
            || name == "Library"
            || name == "AppData"
            || name.ends_with(".app");
        if !hidden && !skipped {
            walk(child, depth - 1, exclusions, repos);
        }
    }
}

/// The branch everything is compared with: `origin/HEAD` when it is set. Otherwise, of the
/// repo's `init.defaultBranch` and the usual names, here or on origin, the one with the
/// newest commit, so a develop that moves ahead of a stale main is the one used.
fn default_ref(repo: &Path) -> Option<String> {
    let remote = git::read_in(
        repo,
        &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
    )
    .map(|t| t.trim().to_string())
    .filter(|r| r.starts_with("refs/remotes/") && ref_exists(repo, r));
    remote.or_else(|| newest_ref(repo, &default_candidates(repo)))
}

/// Full ref names to try, best first: each name as a local branch, then on origin.
fn default_candidates(repo: &Path) -> Vec<String> {
    let configured = git::read_in(repo, &["config", "--get", "init.defaultBranch"])
        .map(|t| t.trim().to_string())
        .filter(|n| git::is_safe_branch_name(n));
    let mut names: Vec<String> = configured.into_iter().collect();
    for name in DEFAULT_NAMES {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    names
        .iter()
        .flat_map(|n| {
            [
                format!("refs/heads/{n}"),
                format!("refs/remotes/origin/{n}"),
            ]
        })
        .collect()
}

/// Of `candidates`, the one that exists with the newest commit; the first one on a tie.
fn newest_ref(repo: &Path, candidates: &[String]) -> Option<String> {
    let mut args = vec![
        "for-each-ref",
        "--format=%(refname)%00%(committerdate:unix)",
    ];
    args.extend(candidates.iter().map(String::as_str));
    let text = git::read_in(repo, &args)?;
    let dates: HashMap<&str, i64> = text
        .lines()
        .filter_map(|line| {
            let (name, date) = line.split_once('\0')?;
            Some((name, date.trim().parse().ok()?))
        })
        .collect();
    candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((dates.get(c.as_str())?, std::cmp::Reverse(i), c)))
        .max()
        .map(|(_, _, c)| c.clone())
}

fn ref_exists(repo: &Path, full_ref: &str) -> bool {
    git::read_in(repo, &["rev-parse", "--verify", "--quiet", full_ref]).is_some()
}

/// True when every change in `branch` is already in `default` though its commits are not,
/// as after "Squash and merge" or a rebase merge: either each of its commits has a twin in
/// `default` (`git cherry` marks all with "-"), or every file it changed since it left
/// `default` is the same there now. Anything git can't answer counts as not merged.
fn is_squash_merged(repo: &Path, default: &str, branch: &str) -> bool {
    let full = format!("refs/heads/{branch}");
    every_commit_has_a_twin(repo, default, &full) || every_change_is_in(repo, default, &full)
}

fn every_commit_has_a_twin(repo: &Path, default: &str, full: &str) -> bool {
    let Some(text) = git::read_in(repo, &["cherry", default, full]) else {
        return false;
    };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    !lines.is_empty() && lines.iter().all(|l| l.starts_with("- "))
}

fn every_change_is_in(repo: &Path, default: &str, full: &str) -> bool {
    let Some(base) = git::read_in(repo, &["merge-base", default, full]) else {
        return false;
    };
    let Some(changed) = changed_files(repo, base.trim(), full) else {
        return false;
    };
    let Some(different) = changed_files(repo, default, full) else {
        return false;
    };
    !changed.is_empty() && changed.is_disjoint(&different)
}

/// The paths whose content differs between two commits, or None when git can't say.
fn changed_files(repo: &Path, from: &str, to: &str) -> Option<HashSet<String>> {
    let text = git::read_in(
        repo,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            from,
            to,
            "--",
        ],
    )?;
    Some(
        text.split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn short_ref(full_ref: &str) -> &str {
    full_ref
        .strip_prefix("refs/heads/")
        .or_else(|| full_ref.strip_prefix("refs/remotes/"))
        .unwrap_or(full_ref)
}

/// One line of `git for-each-ref` output, fields split by NUL.
#[derive(Debug, PartialEq)]
struct RefLine {
    name: String,
    committed: Option<f64>,
    authored: Option<f64>,
    upstream: Option<String>,
    upstream_gone: bool,
    is_head: bool,
    subject: String,
}

const REF_FORMAT: &str = "--format=%(refname)%00%(committerdate:unix)%00%(authordate:unix)%00%(upstream)%00%(upstream:track)%00%(HEAD)%00%(subject)";

fn parse_ref_line(line: &str) -> Option<RefLine> {
    let fields: Vec<&str> = line.split('\0').collect();
    let [refname, committed, authored, upstream, track, head, subject] = fields[..] else {
        return None;
    };
    let seconds = |t: &str| t.trim().parse::<f64>().ok();
    Some(RefLine {
        name: refname.strip_prefix("refs/heads/")?.to_string(),
        committed: seconds(committed),
        authored: seconds(authored),
        upstream: (!upstream.is_empty()).then(|| short_ref(upstream).to_string()),
        upstream_gone: track.contains("gone"),
        is_head: head.trim() == "*",
        subject: subject.to_string(),
    })
}

fn merged_names(repo: &Path, default: &str) -> HashSet<String> {
    let merged = format!("--merged={default}");
    git::read_in(
        repo,
        &["for-each-ref", &merged, "--format=%(refname)", "refs/heads"],
    )
    .unwrap_or_default()
    .lines()
    .filter_map(|l| l.strip_prefix("refs/heads/").map(str::to_string))
    .collect()
}

/// Commits only in `default` and only in `branch`.
fn behind_ahead(repo: &Path, default: &str, branch: &str) -> Option<(u32, u32)> {
    let range = format!("{default}...refs/heads/{branch}");
    let text = git::read_in(repo, &["rev-list", "--left-right", "--count", &range, "--"])?;
    let mut parts = text.split_whitespace().map(|n| n.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??))
}

fn age(seconds: Option<f64>, now: SystemTime) -> Option<i64> {
    let when = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs_f64(seconds?.max(0.0));
    Some(fsutil::days_since(Some(when), now))
}

fn repo_branches(repo: &Path, worktrees: &[git::Worktree], now: SystemTime) -> Vec<Branch> {
    let Some(text) = git::read_in(repo, &["for-each-ref", REF_FORMAT, "refs/heads"]) else {
        return Vec::new();
    };
    let default = default_ref(repo);
    let merged = default
        .as_deref()
        .map(|d| merged_names(repo, d))
        .unwrap_or_default();
    let default_short = default.as_deref().map(short_ref);
    let default_name = default_short.map(|s| s.rsplit_once('/').map_or(s, |(_, n)| n));
    text.lines()
        .filter_map(parse_ref_line)
        .filter(|line| git::is_safe_branch_name(&line.name))
        .map(|line| {
            let checkout = worktrees
                .iter()
                .find(|w| w.branch.as_deref() == Some(&line.name));
            let checked_out = checkout.is_some() || line.is_head;
            let is_merged = merged.contains(&line.name);
            let main_line = MAIN_LINES.contains(&line.name.as_str())
                || default_name == Some(line.name.as_str());
            let counts = default
                .as_deref()
                .and_then(|d| behind_ahead(repo, d, &line.name));
            let squash_merged = !is_merged
                && line.upstream_gone
                && counts.is_some_and(|(_, ahead)| ahead > 0)
                && default
                    .as_deref()
                    .is_some_and(|d| is_squash_merged(repo, d, &line.name));
            Branch {
                repo: repo.to_string_lossy().into_owned(),
                age_days: age(line.committed, now).unwrap_or(0),
                last_commit: line.committed,
                author_date: line.authored,
                subject: line.subject,
                is_current: line.is_head,
                checked_out,
                worktree: checkout
                    .filter(|w| !w.is_main)
                    .map(|w| w.path.to_string_lossy().into_owned()),
                default_branch: default_short.map(str::to_string),
                merged: is_merged,
                upstream: line.upstream,
                upstream_gone: line.upstream_gone,
                behind: counts.map(|c| c.0),
                ahead: counts.map(|c| c.1),
                can_delete: is_merged && !checked_out && !main_line,
                squash_merged,
                can_delete_if_confirmed: squash_merged && !checked_out && !main_line,
                name: line.name,
            }
        })
        .collect()
}

fn linked_worktrees(
    repo: &Path,
    worktrees: &[git::Worktree],
    now: SystemTime,
) -> Vec<LinkedWorktree> {
    worktrees
        .iter()
        .filter(|w| !w.is_main)
        .map(|w| {
            let exists = fsutil::exists(&w.path) && !w.is_prunable;
            let last_commit = exists
                .then(|| git::read_in(&w.path, &["log", "-1", "--format=%ct", "HEAD", "--"]))
                .flatten()
                .and_then(|t| t.trim().parse::<f64>().ok());
            LinkedWorktree {
                repo: repo.to_string_lossy().into_owned(),
                path: w.path.to_string_lossy().into_owned(),
                branch: w.branch.clone(),
                age_days: age(last_commit, now),
                last_commit,
                dirty: exists && (w.is_locked || git::has_work_to_lose(&w.path)),
                prunable: w.is_prunable || !exists,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_one_ref_line() {
        let line = "refs/heads/feat/x\u{0}1700000000\u{0}1690000000\u{0}refs/remotes/origin/feat/x\u{0}[gone]\u{0} \u{0}Fix the thing";
        let parsed = parse_ref_line(line).unwrap();
        assert_eq!(parsed.name, "feat/x");
        assert_eq!(parsed.committed, Some(1_700_000_000.0));
        assert_eq!(parsed.upstream.as_deref(), Some("origin/feat/x"));
        assert!(parsed.upstream_gone);
        assert!(!parsed.is_head);
        assert_eq!(parsed.subject, "Fix the thing");
        assert!(parse_ref_line("refs/tags/v1\u{0}1\u{0}1\u{0}\u{0}\u{0}\u{0}x").is_none());
        assert!(parse_ref_line("garbage").is_none());
    }
}
