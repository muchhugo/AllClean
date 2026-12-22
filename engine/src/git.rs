use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::fsutil;

/// A real git program, or none.
///
/// On a Mac we never call /usr/bin/git, because without the developer tools it
/// opens an install window.
pub fn git_path() -> Option<&'static Path> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(find).as_deref()
}

#[cfg(target_os = "macos")]
fn find() -> Option<PathBuf> {
    [
        "/opt/homebrew/bin/git",
        "/usr/local/bin/git",
        "/Library/Developer/CommandLineTools/usr/bin/git",
        "/Applications/Xcode.app/Contents/Developer/usr/bin/git",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
}

#[cfg(not(target_os = "macos"))]
fn find() -> Option<PathBuf> {
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    let path = std::env::var_os("PATH")?;
    // Only absolute folders: an empty or relative entry would mean "the current folder",
    // and a git program left there must not be the one that runs.
    std::env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

pub fn is_available() -> bool {
    git_path().is_some()
}

/// Somewhere hooks can't be, so a repo's config can't make a change run a program.
const NO_HOOKS: &str = if cfg!(windows) {
    "core.hooksPath=NUL"
} else {
    "core.hooksPath=/dev/null"
};

/// Settings given on the command line win over a repository's own config. A repo found on
/// disk may come from anywhere (a downloaded archive, say), and its `.git/config` must not
/// be able to make git run a program or reach the network while AllClean looks at it.
const SAFE_CONFIG: &[&str] = &[
    // A program git would start to watch the folder.
    "core.fsmonitor=false",
    // Hooks, which some commands run (reference-transaction on `branch -d`, for one).
    NO_HOOKS,
    // A bare repository planted inside a scanned folder is only used when named outright.
    "safe.bareRepository=explicit",
    // No transport at all, so no lazy fetch, remote helper, ssh command or credential helper.
    "protocol.allow=never",
    // `git log` would otherwise start gpg.program when log.showSignature is set.
    "log.showSignature=false",
    // Neither a status nor a branch deletion may start a garbage collection.
    "gc.auto=0",
    "maintenance.auto=false",
    "status.submoduleSummary=false",
];

/// A git command for the repository or worktree at `dir`, with the settings above, no
/// pager, no prompts, no window on Windows, and none of the GIT_* variables AllClean
/// itself was started with (GIT_DIR could point every command at another repository).
fn command(git: &Path, dir: &Path, extra_config: &[String]) -> Command {
    let mut cmd = Command::new(git);
    cmd.arg("--no-pager");
    for setting in SAFE_CONFIG
        .iter()
        .copied()
        .chain(extra_config.iter().map(String::as_str))
    {
        cmd.arg("-c").arg(setting);
    }
    cmd.arg("-C").arg(dir).stdin(Stdio::null());
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            cmd.env_remove(key);
        }
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1");
    // Git looks for the repository in `dir` only, never in a folder above it: if `dir`
    // stopped being a repository, a command must fail rather than act on an enclosing one.
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty())
        && let Ok(ceiling) = std::env::join_paths([parent])
    {
        cmd.env("GIT_CEILING_DIRECTORIES", ceiling);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Runs a read-only git command in `dir`. Returns git's exit code and what it printed.
fn query(dir: &Path, args: &[&str], extra_config: &[String]) -> Option<(i32, String)> {
    let git = git_path()?;
    let out = command(git, dir, extra_config)
        .args(args)
        // A scan must not take locks other tools are waiting on.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some((out.status.code()?, String::from_utf8(out.stdout).ok()?))
}

fn run(dir: &Path, args: &[&str]) -> Option<String> {
    match query(dir, args, &[])? {
        (0, out) => Some(out),
        _ => None,
    }
}

/// Settings that turn off every clean, smudge and process filter git knows of in `dir`.
/// Filters are programs named in config, and `git status` may run a clean filter on a
/// file whose timestamps changed. None when git can't list them, or a name can't be
/// written as a `-c` setting, so the caller can leave the folder alone instead.
fn filters_off(dir: &Path) -> Option<Vec<String>> {
    let keys = match query(
        dir,
        &["config", "-z", "--name-only", "--get-regexp", r"^filter\."],
        &[],
    )? {
        (0, out) => out,
        // Exit code 1: no filter is configured.
        (1, _) => return Some(Vec::new()),
        _ => return None,
    };
    let mut drivers: Vec<&str> = Vec::new();
    for key in keys.split('\0').filter(|k| !k.is_empty()) {
        let driver = key.strip_prefix("filter.")?.rsplit_once('.')?.0;
        if driver.is_empty() || driver.contains('=') || driver.chars().any(char::is_control) {
            return None;
        }
        if !drivers.contains(&driver) {
            drivers.push(driver);
        }
    }
    Some(
        drivers
            .iter()
            .flat_map(|d| {
                ["clean=", "smudge=", "process=", "required=false"]
                    .map(|v| format!("filter.{d}.{v}"))
            })
            .collect(),
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub is_main: bool,
    pub is_prunable: bool,
    /// Locked with `git worktree lock`: its owner asked git to keep it.
    pub is_locked: bool,
}

pub fn parse_worktrees(text: &str) -> Vec<Worktree> {
    let mut result = Vec::new();
    for (index, block) in text.split("\n\n").enumerate() {
        let mut path = None;
        let mut branch = None;
        let mut prunable = false;
        let mut locked = false;
        for line in block.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(p));
            }
            if let Some(b) = line.strip_prefix("branch ") {
                branch = Some(b.trim_start_matches("refs/heads/").to_string());
            }
            if line.starts_with("prunable") {
                prunable = true;
            }
            if line == "locked" || line.starts_with("locked ") {
                locked = true;
            }
        }
        if let Some(path) = path {
            result.push(Worktree {
                path,
                branch,
                is_main: index == 0,
                is_prunable: prunable,
                is_locked: locked,
            });
        }
    }
    result
}

pub fn worktrees(repo: &Path) -> Vec<Worktree> {
    run(repo, &["worktree", "list", "--porcelain"])
        .map(|t| parse_worktrees(&t))
        .unwrap_or_default()
}

/// True when deleting the worktree's folder could lose work: changes not in a commit,
/// files git ignores (a `.env`, a local database), or a commit that no branch, tag or
/// remote branch holds, as on a detached HEAD. Also true when git can't answer.
pub fn has_work_to_lose(worktree: &Path) -> bool {
    has_uncommitted_changes(worktree) || has_commits_only_here(worktree)
}

/// When git can't answer, assume there are changes, so the worktree is left alone.
/// Files git ignores count too: they exist only in this folder.
///
/// A worktree with submodules is one git can't answer for safely: checking them runs git
/// again inside each one, under that submodule's own config.
pub fn has_uncommitted_changes(worktree: &Path) -> bool {
    if worktree.join(".gitmodules").exists() {
        return true;
    }
    let Some(filters) = filters_off(worktree) else {
        return true;
    };
    match query(
        worktree,
        &[
            "status",
            "--porcelain",
            "--ignored",
            "--ignore-submodules=dirty",
        ],
        &filters,
    ) {
        Some((0, out)) => !out.trim().is_empty(),
        _ => true,
    }
}

/// True when HEAD holds a commit that no branch, tag or remote branch reaches: git would
/// forget it once the worktree is gone. Also true when git can't answer.
fn has_commits_only_here(worktree: &Path) -> bool {
    match query(
        worktree,
        &[
            "rev-list",
            "-n",
            "1",
            "HEAD",
            "--not",
            "--branches",
            "--tags",
            "--remotes",
            "--",
        ],
        &[],
    ) {
        Some((0, out)) => !out.trim().is_empty(),
        _ => true,
    }
}

/// Checked right before a worktree's folder goes: true only when git lists `path` as a
/// linked worktree of `repo` that is not locked, and, unless `changes_accepted`, that has
/// no work to lose. Anything git can't confirm keeps the folder.
pub fn worktree_can_go(repo: &Path, path: &Path, changes_accepted: bool) -> bool {
    let wanted = fsutil::real_path(path);
    worktrees(repo)
        .iter()
        .find(|w| fsutil::real_path(&w.path) == wanted)
        .is_some_and(|w| {
            !w.is_main
                && !w.is_locked
                && !w.is_prunable
                && (changes_accepted || !has_work_to_lose(&w.path))
        })
}

pub fn prune(repo: &Path) {
    let _ = run(repo, &["worktree", "prune"]);
}

/// Runs a read-only git command in `repo` and returns what it printed, or None on failure.
pub fn read_in(repo: &Path, args: &[&str]) -> Option<String> {
    run(repo, args)
}

/// Runs a git command that changes `repo`, with its hooks turned off. Returns what git
/// printed, or git's own message when it fails.
pub fn change_in(repo: &Path, args: &[&str]) -> Result<String, String> {
    let git = git_path().ok_or("git was not found")?;
    let out = command(git, repo, &[])
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(stdout)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if stderr.is_empty() { stdout } else { stderr })
    }
}

/// A branch name that is safe to pass to git: never an option, no control characters
/// and none of the characters git itself refuses in a ref name.
pub fn is_safe_branch_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("..")
        && !name.ends_with('/')
        && !name.ends_with(".lock")
        && name.chars().all(|c| {
            !c.is_control() && !matches!(c, ' ' | '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain() {
        let text = "worktree /r/main\nHEAD abc\nbranch refs/heads/main\n\nworktree /r/wt\nHEAD def\nbranch refs/heads/feat/x\n\nworktree /r/gone\nHEAD 123\ndetached\nprunable gitdir file points to non-existent location\n\nworktree /r/usb\nHEAD 456\nbranch refs/heads/usb\nlocked\n\nworktree /r/why\nHEAD 789\ndetached\nlocked on a disk that comes and goes\n";
        let list = parse_worktrees(text);
        assert_eq!(list.len(), 5);
        assert!(!list[0].is_locked && !list[1].is_locked && !list[2].is_locked);
        assert!(list[3].is_locked && list[4].is_locked);
        assert!(list[0].is_main);
        assert_eq!(list[1].branch.as_deref(), Some("feat/x"));
        assert!(!list[1].is_main && !list[1].is_prunable);
        assert!(list[2].is_prunable);
    }

    #[test]
    fn branch_names_that_could_be_options_are_refused() {
        assert!(is_safe_branch_name("feat/x-1"));
        assert!(is_safe_branch_name("claude/fix-é"));
        assert!(!is_safe_branch_name(""));
        assert!(!is_safe_branch_name("-D"));
        assert!(!is_safe_branch_name("--force"));
        assert!(!is_safe_branch_name("a\nb"));
        assert!(!is_safe_branch_name("a\u{7}b"));
        assert!(!is_safe_branch_name("a..b"));
        assert!(!is_safe_branch_name("a b"));
    }
}
