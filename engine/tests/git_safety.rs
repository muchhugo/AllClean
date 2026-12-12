//! A repository found on disk may come from anywhere. Its own config and hooks must not
//! make the engine's git commands run a program.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use allclean_engine::git;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A committed repo whose config and hooks would each leave a file in `marks` if run.
fn hostile_repo(base: &Path) -> (PathBuf, PathBuf) {
    let repo = base.join("repo");
    let marks = base.join("marks");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&marks).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("a.txt"), "a").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "a"]);
    git(&repo, &["branch", "merged"]);

    let mark = |name: &str| format!("touch '{}'", marks.join(name).display());
    for (key, value) in [
        ("core.fsmonitor", mark("fsmonitor")),
        ("filter.evil.clean", format!("{}; cat", mark("clean"))),
        ("filter.evil.process", mark("process")),
        ("filter.evil.required", "true".into()),
        ("log.showSignature", "true".into()),
        ("gpg.program", mark("gpg")),
    ] {
        git(&repo, &["config", key, &value]);
    }
    fs::write(repo.join(".git/info/attributes"), "* filter=evil\n").unwrap();
    let hooks = repo.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    for hook in ["reference-transaction", "post-index-change"] {
        let path = hooks.join(hook);
        fs::write(&path, format!("#!/bin/sh\n{}\n", mark(hook))).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // A new timestamp with the same content: git status has to look inside the file,
    // which is when a clean filter would run.
    let file = fs::File::options()
        .write(true)
        .open(repo.join("a.txt"))
        .unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    (repo, marks)
}

#[test]
fn a_repos_own_config_and_hooks_never_run() {
    if !git::is_available() {
        eprintln!("git not found, skipped");
        return;
    }
    let base = std::env::temp_dir().join(format!("allclean-git-safety-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let (repo, marks) = hostile_repo(&base);

    let worktrees = git::worktrees(&repo);
    assert_eq!(worktrees.len(), 1);
    // The answer itself doesn't matter here, only that nothing ran to get it.
    let _ = git::has_uncommitted_changes(&repo);
    assert!(git::read_in(&repo, &["log", "-1", "--format=%ct", "HEAD", "--"]).is_some());
    git::change_in(&repo, &["branch", "-d", "--", "merged"]).expect("branch deleted");
    git::prune(&repo);

    let ran: Vec<String> = fs::read_dir(&marks)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let _ = fs::remove_dir_all(&base);
    assert!(ran.is_empty(), "the repo made git run: {ran:?}");
}

#[test]
fn a_worktree_with_submodules_counts_as_changed() {
    if !git::is_available() {
        return;
    }
    let base = std::env::temp_dir().join(format!("allclean-git-subm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let repo = base.join("repo");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join("a.txt"), "a").unwrap();
    git(&repo, &["add", "a.txt"]);
    git(&repo, &["commit", "-q", "-m", "a"]);
    assert!(!git::has_uncommitted_changes(&repo));
    fs::write(repo.join(".gitmodules"), "").unwrap();
    git(&repo, &["add", ".gitmodules"]);
    git(&repo, &["commit", "-q", "-m", "modules"]);
    let changed = git::has_uncommitted_changes(&repo);
    let _ = fs::remove_dir_all(&base);
    assert!(changed);
}

#[test]
fn a_folder_that_is_no_longer_a_repo_is_not_mistaken_for_its_parent() {
    if !git::is_available() {
        return;
    }
    let base = std::env::temp_dir().join(format!("allclean-git-ceiling-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let outer = base.join("outer");
    let inner = outer.join("inner");
    fs::create_dir_all(&inner).unwrap();
    git(&outer, &["init", "-q"]);
    fs::write(outer.join("a.txt"), "a").unwrap();
    git(&outer, &["add", "a.txt"]);
    git(&outer, &["commit", "-q", "-m", "a"]);
    let answer = git::read_in(&inner, &["rev-parse", "--show-toplevel"]);
    let _ = fs::remove_dir_all(&base);
    assert_eq!(answer, None);
}
