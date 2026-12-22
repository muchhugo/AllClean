//! Git branches and worktrees in the project folders, with temporary repositories.

use std::ffi::{CStr, CString, c_char};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use allclean_engine::ffi::{
    allclean_delete_branches, allclean_free_string, allclean_list_branches,
};
use serde_json::{Value, json};

fn call(f: unsafe extern "C" fn(*const c_char) -> *mut c_char, json: &str) -> Value {
    let input = CString::new(json).unwrap();
    unsafe {
        let out = f(input.as_ptr());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit(dir: &Path, file: &str) {
    fs::write(dir.join(file), file).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", &format!("add {file}")]);
}

fn git_found() -> bool {
    Command::new("git").arg("--version").output().is_ok()
}

/// A repo with an origin, and branches in every state the listing tells apart.
fn build(base: &Path) -> (PathBuf, PathBuf) {
    let home = base.join("home");
    let repo = home.join("Projects/app");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    commit(&repo, "readme");

    let remote = base.join("remote.git");
    git(base, &["init", "-q", "--bare", remote.to_str().unwrap()]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(&repo, &["remote", "set-head", "origin", "main"]);

    // Merged: its commit is in main and main is pushed.
    git(&repo, &["checkout", "-q", "-b", "done-feature"]);
    commit(&repo, "feature");
    git(&repo, &["checkout", "-q", "main"]);
    git(&repo, &["merge", "-q", "--ff-only", "done-feature"]);
    git(&repo, &["push", "-q", "origin", "main"]);

    // Not merged.
    git(&repo, &["checkout", "-q", "-b", "wip"]);
    commit(&repo, "wip");
    git(&repo, &["checkout", "-q", "main"]);

    // Merged, but its remote branch was deleted.
    git(&repo, &["branch", "old-pr"]);
    git(&repo, &["push", "-q", "-u", "origin", "old-pr"]);
    git(&repo, &["push", "-q", "origin", "--delete", "old-pr"]);
    git(&repo, &["fetch", "-q", "--prune"]);

    // Merged, but checked out in a worktree.
    let wt = repo.join(".worktrees/busy");
    git(
        &repo,
        &["worktree", "add", "-q", "-b", "busy", wt.to_str().unwrap()],
    );
    fs::write(wt.join("scratch.txt"), "not committed").unwrap();

    // A worktree whose folder is gone.
    let gone = repo.join(".worktrees/gone");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lost",
            gone.to_str().unwrap(),
        ],
    );
    fs::remove_dir_all(&gone).unwrap();
    (home, repo)
}

fn branch<'a>(listed: &'a Value, name: &str) -> &'a Value {
    listed["branches"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["name"] == name)
        .unwrap_or_else(|| panic!("{name} in {listed}"))
}

#[test]
fn lists_branches_and_deletes_only_merged_free_ones() {
    if !git_found() {
        return;
    }
    let base = std::env::temp_dir().join(format!("allclean-branches-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let (home, repo) = build(&base);
    let request = json!({ "home": home.to_string_lossy(), "devRoots": ["~/Projects"] });

    let listed = call(allclean_list_branches, &request.to_string());
    assert_eq!(listed["gitAvailable"], true);
    let main = branch(&listed, "main");
    assert_eq!(main["isCurrent"], true);
    assert_eq!(main["defaultBranch"], "origin/main");
    assert_eq!(main["canDelete"], false, "the main line is never offered");
    let done = branch(&listed, "done-feature");
    assert_eq!(done["merged"], true);
    assert_eq!(done["canDelete"], true);
    assert_eq!(done["subject"], "add feature");
    assert_eq!(done["ahead"], 0);
    assert!(done["lastCommit"].as_f64().unwrap() > 1.6e9);
    let wip = branch(&listed, "wip");
    assert_eq!(wip["merged"], false);
    assert_eq!(wip["ahead"], 1);
    assert_eq!(wip["canDelete"], false);
    let old = branch(&listed, "old-pr");
    assert_eq!(old["upstreamGone"], true);
    assert_eq!(old["canDelete"], true);
    let busy = branch(&listed, "busy");
    assert_eq!(busy["checkedOut"], true);
    assert!(busy["worktree"].as_str().unwrap().ends_with("busy"));
    assert_eq!(busy["canDelete"], false);

    let worktrees = listed["worktrees"].as_array().unwrap();
    assert_eq!(worktrees.len(), 2, "{listed}");
    let busy_wt = worktrees.iter().find(|w| w["branch"] == "busy").unwrap();
    assert_eq!(busy_wt["dirty"], true);
    assert_eq!(busy_wt["prunable"], false);
    assert!(busy_wt["lastCommit"].is_number());
    let lost_wt = worktrees.iter().find(|w| w["branch"] == "lost").unwrap();
    assert_eq!(lost_wt["prunable"], true);

    // A hook that would run on any ref change must not run.
    #[cfg(unix)]
    let marker = {
        use std::os::unix::fs::PermissionsExt;
        let marker = base.join("hook-ran");
        let hook = repo.join(".git/hooks/reference-transaction");
        fs::write(
            &hook,
            format!("#!/bin/sh\ntouch '{}'\n", marker.to_string_lossy()),
        )
        .unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        marker
    };

    let repo_text = repo.to_string_lossy();
    let delete = json!({
        "home": home.to_string_lossy(),
        "devRoots": ["~/Projects"],
        "branches": [
            { "repo": repo_text, "name": "done-feature" },
            { "repo": repo_text, "name": "old-pr" },
            { "repo": repo_text, "name": "wip" },
            { "repo": repo_text, "name": "busy" },
            { "repo": repo_text, "name": "main" },
            { "repo": repo_text, "name": "--force" },
            { "repo": repo_text, "name": "no-such-branch" },
            { "repo": base.join("remote.git").to_string_lossy(), "name": "main" },
        ],
    });
    let result = call(allclean_delete_branches, &delete.to_string());
    let results = result["results"].as_array().unwrap();
    let deleted: Vec<&str> = results
        .iter()
        .filter(|r| r["deleted"] == true)
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(deleted, ["done-feature", "old-pr"], "{result}");
    assert!(
        results
            .iter()
            .filter(|r| r["deleted"] == false)
            .all(|r| r["message"].is_string())
    );
    let left = git(&repo, &["branch", "--format=%(refname:short)"]);
    let left: Vec<&str> = left.lines().collect();
    assert_eq!(left, ["busy", "lost", "main", "wip"]);
    #[cfg(unix)]
    assert!(!marker.exists(), "hooks are off");
    let _ = fs::remove_dir_all(&base);
}

/// Worktrees whose folder holds the only copy of something are listed as having changes.
#[test]
fn worktrees_with_work_only_in_their_folder_are_dirty() {
    if !git_found() {
        return;
    }
    let base = std::env::temp_dir().join(format!("allclean-wt-dirty-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let repo = base.join("home/Projects/app");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    fs::write(repo.join(".gitignore"), ".env\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-q", "-m", "ignore .env"]);
    let add = |name: &str| {
        let path = base.join(name);
        git(
            &repo,
            &["worktree", "add", "-q", "-b", name, path.to_str().unwrap()],
        );
        path
    };
    add("clean");
    let ignored = add("ignored");
    fs::write(ignored.join(".env"), "SECRET=1").unwrap();
    let detached = add("detached");
    git(&detached, &["checkout", "-q", "--detach"]);
    git(
        &detached,
        &["commit", "-q", "--allow-empty", "-m", "only here"],
    );
    let locked = add("locked");
    git(&repo, &["worktree", "lock", locked.to_str().unwrap()]);

    let request =
        json!({ "home": base.join("home").to_string_lossy(), "devRoots": ["~/Projects"] });
    let listed = call(allclean_list_branches, &request.to_string());
    let dirty = |name: &str| {
        listed["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["path"].as_str().unwrap().ends_with(name))
            .unwrap_or_else(|| panic!("{name} in {listed}"))["dirty"]
            .clone()
    };
    let _ = fs::remove_dir_all(&base);
    assert_eq!(dirty("clean"), false);
    for name in ["ignored", "detached", "locked"] {
        assert_eq!(dirty(name), true, "{name}");
    }
}

#[test]
fn bad_json_is_an_error_not_a_crash() {
    assert!(call(allclean_list_branches, "{nope")["error"].is_string());
    assert!(call(allclean_delete_branches, "nope")["error"].is_string());
}

fn commit_at(dir: &Path, file: &str, content: &str, date: &str) {
    fs::write(dir.join(file), content).unwrap();
    git(dir, &["add", file]);
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .arg("-C")
        .arg(dir)
        .args(["commit", "-q", "-m", &format!("change {file}")])
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn sandbox(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("startup-branches-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    base
}

/// Pushes `name`, deletes it on the remote and prunes it, as after a merged pull request.
fn push_and_delete_remote(repo: &Path, name: &str) {
    git(repo, &["push", "-q", "-u", "origin", name]);
    git(repo, &["push", "-q", "origin", "--delete", name]);
    git(repo, &["fetch", "-q", "--prune"]);
}

fn delete_request(home: &Path, repo: &Path, names: &[(&str, bool)]) -> String {
    let branches: Vec<Value> = names
        .iter()
        .map(|(name, confirmed)| {
            json!({ "repo": repo.to_string_lossy(), "name": name, "squashConfirmed": confirmed })
        })
        .collect();
    json!({ "home": home.to_string_lossy(), "devRoots": ["~/Projects"], "branches": branches })
        .to_string()
}

fn deleted_names(result: &Value) -> Vec<String> {
    result["results"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["deleted"] == true)
        .map(|r| r["name"].as_str().unwrap().to_string())
        .collect()
}

/// Branches merged with "Squash and merge" or a rebase merge are told apart, and deleted
/// only when the person confirmed each one.
#[test]
fn squash_merged_branches_go_only_when_confirmed() {
    if !git_found() {
        return;
    }
    let base = sandbox("squash");
    let home = base.join("home");
    let repo = home.join("Projects/app");
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    commit(&repo, "readme");
    let remote = base.join("remote.git");
    git(&base, &["init", "-q", "--bare", remote.to_str().unwrap()]);
    git(
        &repo,
        &["remote", "add", "origin", remote.to_str().unwrap()],
    );
    git(&repo, &["push", "-q", "-u", "origin", "main"]);
    git(&repo, &["remote", "set-head", "origin", "main"]);

    // Two commits, squashed into one on main.
    git(&repo, &["checkout", "-q", "-b", "squashed"]);
    commit(&repo, "a");
    commit(&repo, "b");
    push_and_delete_remote(&repo, "squashed");
    // One commit, replayed on main after another change (a rebase merge).
    git(&repo, &["checkout", "-q", "-b", "rebased", "main"]);
    commit(&repo, "c");
    push_and_delete_remote(&repo, "rebased");
    // Squashed too, but a commit was added afterwards.
    git(&repo, &["checkout", "-q", "-b", "more-work", "main"]);
    commit(&repo, "d");
    push_and_delete_remote(&repo, "more-work");
    // Its remote branch is gone, but it was never merged.
    git(&repo, &["checkout", "-q", "-b", "abandoned", "main"]);
    commit(&repo, "e");
    push_and_delete_remote(&repo, "abandoned");
    // Squash merged, but checked out right now in a worktree.
    git(&repo, &["checkout", "-q", "-b", "busy", "main"]);
    commit(&repo, "f");
    push_and_delete_remote(&repo, "busy");

    git(&repo, &["checkout", "-q", "main"]);
    commit(&repo, "unrelated");
    for branch in ["squashed", "more-work", "busy"] {
        git(&repo, &["merge", "-q", "--squash", branch]);
        git(&repo, &["commit", "-q", "-m", &format!("{branch} (#1)")]);
    }
    git(&repo, &["cherry-pick", "rebased"]);
    git(&repo, &["push", "-q", "origin", "main"]);
    git(&repo, &["checkout", "-q", "more-work"]);
    commit(&repo, "later");
    git(&repo, &["checkout", "-q", "main"]);
    let wt = base.join("busy-wt");
    git(
        &repo,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "busy"],
    );

    let request = json!({ "home": home.to_string_lossy(), "devRoots": ["~/Projects"] });
    let listed = call(allclean_list_branches, &request.to_string());
    for name in ["squashed", "rebased"] {
        let b = branch(&listed, name);
        assert_eq!(b["merged"], false, "{name}");
        assert_eq!(b["squashMerged"], true, "{name}");
        assert_eq!(b["canDelete"], false, "{name}: git's -d would refuse it");
        assert_eq!(b["canDeleteIfConfirmed"], true, "{name}");
    }
    for name in ["more-work", "abandoned"] {
        assert_eq!(branch(&listed, name)["squashMerged"], false, "{name}");
        assert_eq!(
            branch(&listed, name)["canDeleteIfConfirmed"],
            false,
            "{name}"
        );
    }
    let busy = branch(&listed, "busy");
    assert_eq!(busy["squashMerged"], true);
    assert_eq!(busy["canDeleteIfConfirmed"], false, "checked out");

    // Not confirmed: nothing goes.
    let result = call(
        allclean_delete_branches,
        &delete_request(&home, &repo, &[("squashed", false), ("rebased", false)]),
    );
    assert!(deleted_names(&result).is_empty(), "{result}");

    // After the listing, more work lands on the branch: the check before deleting sees it.
    git(&repo, &["checkout", "-q", "rebased"]);
    commit(&repo, "after-listing");
    git(&repo, &["checkout", "-q", "main"]);

    let result = call(
        allclean_delete_branches,
        &delete_request(
            &home,
            &repo,
            &[
                ("squashed", true),
                ("rebased", true),
                ("more-work", true),
                ("abandoned", true),
                ("busy", true),
            ],
        ),
    );
    assert_eq!(deleted_names(&result), ["squashed"], "{result}");
    let left = git(&repo, &["branch", "--format=%(refname:short)"]);
    let left: Vec<&str> = left.lines().collect();
    assert_eq!(left, ["abandoned", "busy", "main", "more-work", "rebased"]);
    let _ = fs::remove_dir_all(&base);
}

/// Without origin/HEAD, the default branch is the newest of the usual names: a develop
/// ahead of an old main, or a trunk when there is nothing else.
#[test]
fn the_default_branch_can_be_develop_or_trunk() {
    if !git_found() {
        return;
    }
    let base = sandbox("default");
    let home = base.join("home");
    let flow = home.join("Projects/flow");
    fs::create_dir_all(&flow).unwrap();
    git(&flow, &["init", "-q"]);
    commit_at(&flow, "readme", "1", "2024-01-01T10:00:00");
    git(&flow, &["checkout", "-q", "-b", "develop"]);
    git(&flow, &["checkout", "-q", "-b", "feature"]);
    commit_at(&flow, "feature", "2", "2024-02-01T10:00:00");
    git(&flow, &["checkout", "-q", "develop"]);
    git(&flow, &["merge", "-q", "--ff-only", "feature"]);
    commit_at(&flow, "next", "3", "2024-03-01T10:00:00");

    let solo = home.join("Projects/solo");
    fs::create_dir_all(&solo).unwrap();
    git(&solo, &["init", "-q"]);
    commit_at(&solo, "readme", "1", "2024-01-01T10:00:00");
    git(&solo, &["branch", "-m", "trunk"]);
    git(&solo, &["branch", "done"]);

    let request = json!({ "home": home.to_string_lossy(), "devRoots": ["~/Projects"] });
    let listed = call(allclean_list_branches, &request.to_string());
    let in_repo = |repo: &Path, name: &str| -> Value {
        listed["branches"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["repo"] == repo.to_string_lossy().as_ref() && b["name"] == name)
            .unwrap_or_else(|| panic!("{name} in {listed}"))
            .clone()
    };
    let feature = in_repo(&flow, "feature");
    assert_eq!(feature["defaultBranch"], "develop");
    assert_eq!(feature["merged"], true);
    assert_eq!(feature["canDelete"], true);
    let done = in_repo(&solo, "done");
    assert_eq!(done["defaultBranch"], "trunk");
    assert_eq!(done["canDelete"], true);
    let _ = fs::remove_dir_all(&base);
}
