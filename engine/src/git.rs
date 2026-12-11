use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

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
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

pub fn is_available() -> bool {
    git_path().is_some()
}

fn run(args: &[&std::ffi::OsStr]) -> Option<String> {
    let git = git_path()?;
    let mut cmd = Command::new(git);
    // A repo found on disk may come from anywhere. Its config must not make git run a program
    // (core.fsmonitor), and a scan must not take locks other tools are waiting on.
    cmd.args(["-c", "core.fsmonitor=false"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8(out.stdout).ok()
}

fn in_repo<'a>(repo: &'a Path, rest: &[&'a str]) -> Vec<&'a std::ffi::OsStr> {
    let mut v: Vec<&std::ffi::OsStr> = vec!["-C".as_ref(), repo.as_os_str()];
    v.extend(rest.iter().map(|s| std::ffi::OsStr::new(*s)));
    v
}

#[derive(Debug, Clone, PartialEq)]
pub struct Worktree {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub is_main: bool,
    pub is_prunable: bool,
}

pub fn parse_worktrees(text: &str) -> Vec<Worktree> {
    let mut result = Vec::new();
    for (index, block) in text.split("\n\n").enumerate() {
        let mut path = None;
        let mut branch = None;
        let mut prunable = false;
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
        }
        if let Some(path) = path {
            result.push(Worktree {
                path,
                branch,
                is_main: index == 0,
                is_prunable: prunable,
            });
        }
    }
    result
}

pub fn worktrees(repo: &Path) -> Vec<Worktree> {
    run(&in_repo(repo, &["worktree", "list", "--porcelain"]))
        .map(|t| parse_worktrees(&t))
        .unwrap_or_default()
}

/// When git can't answer, assume there are changes, so the worktree is left alone.
pub fn has_uncommitted_changes(worktree: &Path) -> bool {
    match run(&in_repo(worktree, &["status", "--porcelain"])) {
        Some(out) => !out.trim().is_empty(),
        None => true,
    }
}

pub fn prune(repo: &Path) {
    let _ = run(&in_repo(repo, &["worktree", "prune"]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain() {
        let text = "worktree /r/main\nHEAD abc\nbranch refs/heads/main\n\nworktree /r/wt\nHEAD def\nbranch refs/heads/feat/x\n\nworktree /r/gone\nHEAD 123\ndetached\nprunable gitdir file points to non-existent location\n";
        let list = parse_worktrees(text);
        assert_eq!(list.len(), 3);
        assert!(list[0].is_main);
        assert_eq!(list[1].branch.as_deref(), Some("feat/x"));
        assert!(!list[1].is_main && !list[1].is_prunable);
        assert!(list[2].is_prunable);
    }
}
