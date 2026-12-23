use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::apps::InstalledApps;
use crate::catalog::{self, Roots};
use crate::fsutil;
use crate::git;
use crate::guard::Guard;
use crate::model::{FailReason, Rule, TrashRequest, TrashResult, TrashTarget};
use crate::options::Exclusions;
use crate::privacy;
use crate::receipts::{Bin, Recorder, SystemBin};
use crate::sweep;
use crate::volumes;

fn context() -> trash::TrashContext {
    #[allow(unused_mut)]
    let mut ctx = trash::TrashContext::default();
    #[cfg(target_os = "macos")]
    {
        // The system call, like Finder's "Move to Trash", without asking to control Finder.
        // "Put Back" still works from the Trash.
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        ctx.set_delete_method(DeleteMethod::NsFileManager);
    }
    ctx
}

/// Where the catalog's places are for this request.
fn roots_for(request: &TrashRequest) -> Roots {
    let home = request
        .home
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(fsutil::home);
    let temp = request
        .temp_dir
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    Roots::of_this_system(&home, &temp, request.home.is_none())
}

fn guard_for(request: &TrashRequest, roots: &Roots) -> Guard {
    Guard::new(
        Exclusions::new(&request.rules, &roots.home),
        &roots.home,
        &roots.temp,
    )
    .with_volumes(volumes::validated(&request.volumes))
    .with_places(catalog::places_outside_home(roots))
}

/// What [`move_to_trash`] would do with `path` under these rules, before looking at what is
/// on the disk: `None` when it is on the "never delete" list, otherwise whether it may go.
pub(crate) fn guard_verdict(rules: &[Rule], home: &Path, path: &Path) -> Option<bool> {
    let request = TrashRequest {
        rules: rules.to_vec(),
        home: Some(home.to_string_lossy().into_owned()),
        ..TrashRequest::default()
    };
    let roots = roots_for(&request);
    let guard = guard_for(&request, &roots);
    if guard.is_protected(path) {
        return None;
    }
    Some(guard.allows(path))
}

/// Deletes a file or a folder for good, as much of it as the system lets go: one locked
/// file doesn't stop the rest. A link is removed itself, never what it points to.
fn delete_for_good(path: &Path) -> io::Result<()> {
    std::fs::symlink_metadata(path)?;
    sweep::remove_what_can_go(path)
}

/// Unlike `Path::exists`, this does not follow a link or mistake an I/O error for absence.
fn is_missing(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_err_and(|err| err.kind() == io::ErrorKind::NotFound)
}

/// A git worktree is checked again right before it goes: the scan may be old, and work
/// may have landed in it since. Anything else needs no such check.
fn worktree_may_go(item: &TrashTarget) -> bool {
    item.git_repo.as_deref().is_none_or(|repo| {
        git::worktree_can_go(
            Path::new(repo),
            Path::new(&item.path),
            item.changes_accepted,
        )
    })
}

/// A duplicate goes only while the copy that stays is still there: another file, of the
/// same size. It may have gone from another page since the list was made.
fn kept_copy_is_there(item: &TrashTarget) -> bool {
    let Some(kept) = item.duplicate_of.as_deref().map(Path::new) else {
        return true;
    };
    let path = Path::new(&item.path);
    let (Ok(own), Ok(other)) = (
        std::fs::symlink_metadata(path),
        std::fs::symlink_metadata(kept),
    ) else {
        return false;
    };
    own.is_file()
        && other.is_file()
        && own.len() == other.len()
        && fsutil::real_path(path) != fsutil::real_path(kept)
}

/// Moves each item to the Trash (the Recycle Bin on Windows), or deletes it for good when the
/// request says so. Items the guard does not allow are refused and left in place either way.
/// Afterwards, tells git about worktrees deleted for good or already gone. A worktree moved
/// to the Trash stays known to git, so "Put Back" gives a working worktree again.
///
/// What went to the Trash is kept under the result's `receipt`, so it alone can later be
/// emptied from the Trash or put back ([`crate::receipts`]).
pub fn move_to_trash(request: &TrashRequest) -> TrashResult {
    move_with(request, &system_trash, &SystemBin)
}

/// Turns what the Trash said into an I/O error whose kind keeps the cause, so the reason
/// an item stayed can be told.
fn trash_error(error: trash::Error) -> io::Error {
    match error {
        trash::Error::Os { code, description } if cfg!(windows) => {
            io::Error::new(windows_error_kind(code as u32), description)
        }
        trash::Error::CouldNotAccess { target } => {
            io::Error::new(io::ErrorKind::PermissionDenied, target)
        }
        // The Mac's NSFileManager: "you don't have permission" is Cocoa error 513 or 257.
        trash::Error::Unknown { description }
            if description.contains("Code=513") || description.contains("Code=257") =>
        {
            io::Error::new(io::ErrorKind::PermissionDenied, description)
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        trash::Error::FileSystem { source, .. } => source,
        other => io::Error::other(other.to_string()),
    }
}

/// What a Windows error code from the Recycle Bin means for the person: a file another
/// program holds, a place they may not change, or something else.
fn windows_error_kind(code: u32) -> io::ErrorKind {
    const ACCESS_DENIED: u32 = 0x8007_0005;
    const SHARING_VIOLATION: u32 = 0x8007_0020;
    const LOCK_VIOLATION: u32 = 0x8007_0021;
    const COPY_REQUIRES_ELEVATION: u32 = 0x8027_0002;
    const COPY_ACCESS_DENIED_SRC: u32 = 0x8027_0021;
    const COPY_SHARING_VIOLATION_SRC: u32 = 0x8027_0027;
    match code {
        SHARING_VIOLATION | LOCK_VIOLATION | COPY_SHARING_VIOLATION_SRC => {
            io::ErrorKind::ResourceBusy
        }
        ACCESS_DENIED | COPY_ACCESS_DENIED_SRC | COPY_REQUIRES_ELEVATION => {
            io::ErrorKind::PermissionDenied
        }
        _ => io::ErrorKind::Other,
    }
}

/// Why a removal the system refused failed, as the person should hear it.
fn failure_reason(error: &io::Error) -> FailReason {
    // ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION, from deleting for good on Windows.
    let windows_in_use = cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33));
    match error.kind() {
        io::ErrorKind::PermissionDenied => FailReason::NoPermission,
        io::ErrorKind::ResourceBusy | io::ErrorKind::ExecutableFileBusy => FailReason::InUse,
        _ if windows_in_use => FailReason::InUse,
        _ => FailReason::Other,
    }
}

/// Why the guard keeps `path`: protected by "never delete", or outside the cleanable places.
fn refusal_reason(guard: &Guard, path: &Path) -> FailReason {
    if guard.is_protected(path) {
        FailReason::Protected
    } else {
        FailReason::OutsidePlaces
    }
}

/// Moves `path` to this computer's Trash. Gives back where it went when the system says.
#[cfg(not(target_os = "macos"))]
fn system_trash(path: &Path) -> io::Result<Option<PathBuf>> {
    context().delete(path).map_err(trash_error)?;
    Ok(None)
}

/// The Mac says where the item went, the way Finder's "Move to Trash" does it.
#[cfg(target_os = "macos")]
fn system_trash(path: &Path) -> io::Result<Option<PathBuf>> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let full = match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => std::fs::canonicalize(parent)?.join(name),
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    let Some(text) = full.to_str() else {
        // Not UTF-8: moved the usual way, without knowing where it went.
        context().delete(path).map_err(trash_error)?;
        return Ok(None);
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|e| {
            trash_error(trash::Error::Unknown {
                description: e.to_string(),
            })
        })?;
    Ok(landed
        .and_then(|url| url.path())
        .map(|p| PathBuf::from(p.to_string())))
}

/// [`move_to_trash`], with `to_trash` doing the move to the Trash and `bin` telling where
/// each item went.
fn move_with(
    request: &TrashRequest,
    to_trash: &dyn Fn(&Path) -> io::Result<Option<PathBuf>>,
    bin: &dyn Bin,
) -> TrashResult {
    let recorder = Recorder::new(bin);
    let to_trash = |p: &Path| recorder.trash(p, to_trash);
    let roots = roots_for(request);
    let guard = guard_for(request, &roots);
    let swept = catalog::swept_places(&roots);
    let running = InstalledApps::running_only(&request.running);
    let remove = |p: &Path| {
        if request.permanent {
            delete_for_good(p)
        } else {
            to_trash(p)
        }
    };
    let mut result = TrashResult::default();
    let mut repos: BTreeSet<PathBuf> = BTreeSet::new();
    for item in &request.items {
        let path = Path::new(&item.path);
        if item.path.is_empty() {
            continue;
        }
        // History, cookies and recent items: only the exact files of that group, and only
        // while its browser is closed.
        if item.privacy {
            clean_privacy(&mut result, item, &roots.home, &guard, &running, &remove);
            continue;
        }
        // A folder cleaned from the inside, like the temporary folder: the folder stays,
        // and entries in use or not ours are skipped without making the clean fail.
        if let Some(place) = catalog::swept_place(&swept, path) {
            if guard.is_protected(path) {
                refuse(&mut result, item, FailReason::Protected);
                continue;
            }
            if is_missing(path) {
                result.missing.push(item.path.clone());
                continue;
            }
            let remove = |p: &Path| {
                if request.permanent {
                    sweep::remove_what_can_go(p)
                } else {
                    to_trash(p)
                }
            };
            let allowed = |p: &Path| guard.allows(p) && !guard.holds_protected(p);
            let outcome = sweep::clean(path, &place.sweep, &allowed, &remove);
            result.skipped += outcome.skipped;
            result.skipped_bytes += outcome.kept_bytes;
            result
                .swept_bytes
                .insert(item.path.clone(), outcome.removed_bytes);
            result.done.push(item.path.clone());
            continue;
        }
        if !guard.allows(path) {
            refuse(&mut result, item, refusal_reason(&guard, path));
            continue;
        }
        if guard.holds_protected(path) {
            refuse(&mut result, item, FailReason::Protected);
            continue;
        }
        if is_missing(path) {
            result.missing.push(item.path.clone());
            // A worktree folder deleted outside the app still needs git to forget it.
            repos.extend(item.git_repo.as_deref().map(PathBuf::from));
            continue;
        }
        if !worktree_may_go(item) {
            refuse(&mut result, item, FailReason::WorktreeChanged);
            continue;
        }
        if !kept_copy_is_there(item) {
            refuse(&mut result, item, FailReason::KeptCopyGone);
            continue;
        }
        match remove(path) {
            Ok(()) => result.done.push(item.path.clone()),
            Err(_) if is_missing(path) => result.missing.push(item.path.clone()),
            Err(error) => {
                result.failed.push(item.path.clone());
                result
                    .reasons
                    .insert(item.path.clone(), failure_reason(&error));
                continue;
            }
        }
        if request.permanent {
            repos.extend(item.git_repo.as_deref().map(PathBuf::from));
        }
    }
    for repo in repos {
        git::prune(&repo);
    }
    if !request.permanent {
        result.receipt = recorder.finish();
    }
    result
}

/// Cleans the privacy item `item` (history, cookies, recent items) with `remove`, and files
/// it under done, missing, refused or failed, with the reason when it stayed.
fn clean_privacy(
    result: &mut TrashResult,
    item: &TrashTarget,
    home: &Path,
    guard: &Guard,
    running: &InstalledApps,
    remove: &dyn Fn(&Path) -> io::Result<()>,
) {
    // The first file the system refused tells why the item stayed.
    let first_error = std::cell::Cell::new(None);
    let remove = |p: &Path| {
        remove(p).inspect_err(|error| {
            if first_error.get().is_none() {
                first_error.set(Some(failure_reason(error)));
            }
        })
    };
    let path = Path::new(&item.path);
    match privacy::clean(path, home, privacy::Os::current(), guard, running, &remove) {
        privacy::Outcome::Done => result.done.push(item.path.clone()),
        privacy::Outcome::Missing => result.missing.push(item.path.clone()),
        privacy::Outcome::Refused(reason) => refuse(result, item, reason),
        privacy::Outcome::Failed => {
            result.failed.push(item.path.clone());
            let reason = first_error.get().unwrap_or(FailReason::Other);
            result.reasons.insert(item.path.clone(), reason);
        }
    }
}

/// Leaves `item` where it is, saying why.
fn refuse(result: &mut TrashResult, item: &TrashTarget, reason: FailReason) {
    result.refused.push(item.path.clone());
    result.reasons.insert(item.path.clone(), reason);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn missing_items_do_not_count_as_cleaned() {
        let home = std::env::temp_dir().join(format!("allclean-trash-{}", std::process::id()));
        let missing = home.join("Downloads/not-here-allclean-test");
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: missing.to_string_lossy().into_owned(),
                ..TrashTarget::default()
            }],
            home: Some(home.to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        for permanent in [false, true] {
            let req = TrashRequest {
                permanent,
                ..req.clone()
            };
            let res = move_to_trash(&req);
            assert!(res.done.is_empty());
            assert_eq!(res.missing, vec![missing.to_string_lossy().into_owned()]);
            assert!(res.failed.is_empty() && res.refused.is_empty());
        }

        // Check the JSON bridge that the macOS interface uses, not just the Rust struct.
        let payload = std::ffi::CString::new(serde_json::to_string(&req).unwrap()).unwrap();
        let wire: serde_json::Value = unsafe {
            let ptr = crate::ffi::allclean_move_to_trash(payload.as_ptr());
            assert!(!ptr.is_null());
            let text = std::ffi::CStr::from_ptr(ptr).to_bytes().to_vec();
            crate::ffi::allclean_free_string(ptr);
            serde_json::from_slice(&text).unwrap()
        };
        assert_eq!(wire["done"], serde_json::json!([]));
        assert_eq!(
            wire["missing"],
            serde_json::json!([missing.to_string_lossy()])
        );
    }

    /// A repo with one commit, its `.gitignore` and a linked worktree on its own branch,
    /// inside a home folder of its own. None when git is not installed.
    struct WorktreeSandbox {
        home: PathBuf,
        repo: PathBuf,
        worktree: PathBuf,
    }

    impl WorktreeSandbox {
        fn new(name: &str) -> Option<WorktreeSandbox> {
            if !git::is_available() {
                return None;
            }
            let home =
                std::env::temp_dir().join(format!("allclean-wt-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&home);
            let sandbox = WorktreeSandbox {
                repo: home.join("Projects/app"),
                worktree: home.join("Projects/app-feature"),
                home,
            };
            std::fs::create_dir_all(&sandbox.repo).unwrap();
            sandbox.git(&sandbox.repo, &["init", "-q"]);
            std::fs::write(sandbox.repo.join(".gitignore"), ".env\n").unwrap();
            sandbox.git(&sandbox.repo, &["add", ".gitignore"]);
            sandbox.git(&sandbox.repo, &["commit", "-q", "-m", "init"]);
            let path = sandbox.worktree.to_string_lossy().into_owned();
            sandbox.git(
                &sandbox.repo,
                &["worktree", "add", "-q", "-b", "feature", &path],
            );
            Some(sandbox)
        }

        fn git(&self, dir: &Path, args: &[&str]) -> String {
            let out = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?} failed");
            String::from_utf8_lossy(&out.stdout).into_owned()
        }

        fn request(&self, permanent: bool, changes_accepted: bool) -> TrashRequest {
            TrashRequest {
                items: vec![TrashTarget {
                    path: self.worktree.to_string_lossy().into_owned(),
                    git_repo: Some(self.repo.to_string_lossy().into_owned()),
                    changes_accepted,
                    ..TrashTarget::default()
                }],
                permanent,
                home: Some(self.home.to_string_lossy().into_owned()),
                // The test's home sits in the temporary folder, which is itself a cleanable place.
                temp_dir: Some(self.home.join("other-temp").to_string_lossy().into_owned()),
                ..TrashRequest::default()
            }
        }

        /// True while git still lists the worktree.
        fn known_to_git(&self) -> bool {
            self.git(&self.repo, &["worktree", "list", "--porcelain"])
                .contains("app-feature")
        }

        fn assert_refused(&self, request: &TrashRequest, why: &str) {
            let res = move_to_trash(request);
            assert_eq!(res.refused.len(), 1, "{why}");
            assert!(res.done.is_empty(), "{why}");
            assert!(self.worktree.exists(), "{why}");
        }
    }

    impl Drop for WorktreeSandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.home);
        }
    }

    #[test]
    fn a_worktree_already_gone_is_still_pruned() {
        let Some(s) = WorktreeSandbox::new("gone") else {
            return;
        };
        std::fs::remove_dir_all(&s.worktree).unwrap();
        let res = move_to_trash(&s.request(false, false));
        assert_eq!(res.missing, vec![s.worktree.to_string_lossy().into_owned()]);
        assert!(!s.known_to_git());
    }

    #[test]
    fn a_worktree_that_got_changes_since_the_scan_is_refused() {
        let Some(s) = WorktreeSandbox::new("changed") else {
            return;
        };
        std::fs::write(s.worktree.join("notes.txt"), b"new work").unwrap();
        s.assert_refused(&s.request(true, false), "changes not in a commit");
        assert!(s.worktree.join("notes.txt").exists());

        // Chosen knowing it has changes: it goes, and git forgets it.
        let res = move_to_trash(&s.request(true, true));
        assert_eq!(res.done.len(), 1);
        assert!(!s.worktree.exists());
        assert!(!s.known_to_git());
    }

    #[test]
    fn ignored_files_count_as_work_to_lose() {
        let Some(s) = WorktreeSandbox::new("ignored") else {
            return;
        };
        std::fs::write(s.worktree.join(".env"), b"SECRET=1").unwrap();
        s.assert_refused(&s.request(true, false), "an ignored .env");
    }

    #[test]
    fn a_commit_no_branch_holds_counts_as_work_to_lose() {
        let Some(s) = WorktreeSandbox::new("detached") else {
            return;
        };
        s.git(&s.worktree, &["checkout", "-q", "--detach"]);
        s.git(
            &s.worktree,
            &["commit", "-q", "--allow-empty", "-m", "only here"],
        );
        s.assert_refused(&s.request(true, false), "a detached commit");

        // The same detached HEAD, once a branch holds its commit, has nothing to lose.
        s.git(&s.worktree, &["branch", "kept"]);
        let res = move_to_trash(&s.request(true, false));
        assert_eq!(res.done.len(), 1);
    }

    #[test]
    fn a_locked_worktree_is_always_refused() {
        let Some(s) = WorktreeSandbox::new("locked") else {
            return;
        };
        let path = s.worktree.to_string_lossy().into_owned();
        s.git(&s.repo, &["worktree", "lock", &path]);
        s.assert_refused(&s.request(true, false), "locked");
        s.assert_refused(&s.request(true, true), "locked, changes accepted");
        assert!(s.known_to_git());
    }

    #[test]
    fn a_worktree_moved_to_the_trash_can_be_put_back() {
        let Some(s) = WorktreeSandbox::new("put-back") else {
            return;
        };
        let trash = s.home.join("Trash/app-feature");
        std::fs::create_dir_all(trash.parent().unwrap()).unwrap();
        let res = move_with(
            &s.request(false, false),
            &|p| std::fs::rename(p, &trash).map(|()| None),
            &crate::receipts::SystemBin,
        );
        assert_eq!(res.done.len(), 1);
        assert!(!s.worktree.exists());
        assert!(
            s.known_to_git(),
            "git must not forget a worktree in the Trash"
        );

        // "Put Back", and the worktree works as before.
        std::fs::rename(&trash, &s.worktree).unwrap();
        s.git(&s.worktree, &["status", "--porcelain"]);
        assert_eq!(
            s.git(&s.worktree, &["branch", "--show-current"]).trim(),
            "feature"
        );
    }

    #[test]
    fn deletes_for_good_only_inside_cleanable_places() {
        let home = std::env::temp_dir().join(format!("allclean-perm-{}", std::process::id()));
        let caches = home.join("Library/Caches/com.example.perm");
        std::fs::create_dir_all(caches.join("nested")).unwrap();
        std::fs::write(caches.join("nested/blob.bin"), b"x").unwrap();
        let kept = home.join("Library/Keychains/keep.db");
        std::fs::create_dir_all(kept.parent().unwrap()).unwrap();
        std::fs::write(&kept, b"keep").unwrap();
        let target = |p: &Path| TrashTarget {
            path: p.to_string_lossy().into_owned(),
            ..TrashTarget::default()
        };
        let req = TrashRequest {
            items: vec![target(&caches), target(&kept)],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            // The test's home sits in the temporary folder, which is itself a cleanable place.
            temp_dir: Some(home.join("other-temp").to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert_eq!(res.done, vec![caches.to_string_lossy().into_owned()]);
        assert_eq!(res.refused.len(), 1);
        assert!(!caches.exists());
        assert!(kept.exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[cfg(unix)]
    #[test]
    fn deleting_a_link_for_good_keeps_what_it_points_to() {
        let home = std::env::temp_dir().join(format!("allclean-perm-link-{}", std::process::id()));
        let outside = home.join("Documents/precious");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("a.txt"), b"a").unwrap();
        let caches = home.join("Library/Caches");
        std::fs::create_dir_all(&caches).unwrap();
        let link = caches.join("link-to-docs");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: link.to_string_lossy().into_owned(),
                ..TrashTarget::default()
            }],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            // The test's home sits in the temporary folder, which is itself a cleanable place.
            temp_dir: Some(home.join("other-temp").to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert!(res.done.len() + res.refused.len() == 1);
        assert!(outside.join("a.txt").exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn the_temp_folder_is_cleaned_from_inside_and_new_files_stay() {
        let base =
            std::env::temp_dir().join(format!("allclean-sweep-trash-{}", std::process::id()));
        let home = base.join("home");
        let temp = base.join("temp");
        std::fs::create_dir_all(temp.join("old-job")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(temp.join("old-job/setup.tmp"), b"x").unwrap();
        std::fs::write(temp.join("old.log"), b"x").unwrap();
        std::fs::write(temp.join("new.tmp"), b"x").unwrap();
        // Two days from now, everything written here is two days old, except this file
        // that changes then.
        set_modified(&temp.join("new.tmp"), SystemTime::now() + TWO_DAYS);

        let req = TrashRequest {
            items: vec![TrashTarget {
                path: temp.to_string_lossy().into_owned(),
                ..TrashTarget::default()
            }],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(temp.to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        // Today nothing is a day old yet.
        assert_eq!(move_to_trash(&req).skipped, 3);
        let res = two_days_later(|| move_to_trash(&req));
        assert_eq!(res.done, vec![temp.to_string_lossy().into_owned()]);
        assert!(res.failed.is_empty() && res.refused.is_empty());
        assert!(temp.exists(), "the folder itself stays");
        assert!(!temp.join("old.log").exists());
        assert!(!temp.join("old-job").exists());
        assert!(temp.join("new.tmp").exists(), "too new to go");
        assert_eq!(res.skipped, 1);
        std::fs::remove_dir_all(&base).ok();
    }

    fn pattern_rule(value: &str) -> crate::model::Rule {
        crate::model::Rule {
            kind: crate::model::RuleKind::Pattern,
            value: value.into(),
            note: String::new(),
        }
    }

    #[test]
    fn a_folder_holding_a_never_delete_match_is_refused() {
        let home =
            std::env::temp_dir().join(format!("allclean-perm-pattern-{}", std::process::id()));
        let art = home.join("Projects/art");
        std::fs::create_dir_all(art.join("drafts")).unwrap();
        std::fs::write(art.join("drafts/cover.psd"), b"keep").unwrap();
        let plain = home.join("Projects/build");
        std::fs::create_dir_all(&plain).unwrap();
        std::fs::write(plain.join("out.o"), b"x").unwrap();
        let target = |p: &Path| TrashTarget {
            path: p.to_string_lossy().into_owned(),
            ..TrashTarget::default()
        };
        let req = TrashRequest {
            items: vec![target(&art), target(&plain)],
            rules: vec![pattern_rule("*.psd")],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(home.join("other-temp").to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert_eq!(res.refused, vec![art.to_string_lossy().into_owned()]);
        assert_eq!(res.done, vec![plain.to_string_lossy().into_owned()]);
        assert!(art.join("drafts/cover.psd").exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_temp_sweep_skips_only_the_entry_holding_a_never_delete_match() {
        let base =
            std::env::temp_dir().join(format!("allclean-sweep-pattern-{}", std::process::id()));
        let home = base.join("home");
        let temp = base.join("temp");
        std::fs::create_dir_all(temp.join("export")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(temp.join("export/cover.psd"), b"keep").unwrap();
        std::fs::write(temp.join("old.log"), b"x").unwrap();
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: temp.to_string_lossy().into_owned(),
                ..TrashTarget::default()
            }],
            rules: vec![pattern_rule("*.psd")],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(temp.to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = two_days_later(|| move_to_trash(&req));
        assert_eq!(res.done, vec![temp.to_string_lossy().into_owned()]);
        assert!(temp.join("export/cover.psd").exists());
        assert!(!temp.join("old.log").exists());
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn a_cleanup_to_the_trash_keeps_a_receipt_of_what_it_moved() {
        use crate::receipts::tests::{FakeBin, empty_from};
        let base = std::env::temp_dir().join(format!("allclean-receipt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (home, temp) = (base.join("home"), base.join("temp"));
        let caches = home.join("Library/Caches/com.example.receipt");
        std::fs::create_dir_all(&caches).unwrap();
        std::fs::write(caches.join("blob.bin"), b"x").unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(temp.join("old.log"), b"x").unwrap();
        std::fs::write(temp.join("older.log"), b"x").unwrap();
        let bin = FakeBin::new(&base.join("bin"));
        // Someone else's file, already in the Trash.
        std::fs::write(home.join("notes.txt"), b"keep").unwrap();
        bin.take(&home.join("notes.txt")).unwrap();
        let target = |p: &Path| TrashTarget {
            path: p.to_string_lossy().into_owned(),
            ..TrashTarget::default()
        };
        let req = TrashRequest {
            items: vec![target(&caches), target(&temp)],
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(temp.to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = two_days_later(|| move_with(&req, &|p| bin.take(p), &bin));
        assert_eq!(res.done.len(), 2);
        // The cache folder, and each entry swept out of the temporary folder.
        let receipt = res.receipt.expect("a receipt");
        assert_eq!(receipt.count, 3);
        assert_eq!(empty_from(&bin, receipt.id).done.len(), 3);
        assert_eq!(bin.len(), 1, "only what this cleanup moved left the Trash");

        // Deleting for good keeps no receipt: there is nothing to put back.
        std::fs::create_dir_all(&caches).unwrap();
        std::fs::write(caches.join("blob.bin"), b"x").unwrap();
        let req = TrashRequest {
            items: vec![target(&caches)],
            permanent: true,
            ..req
        };
        assert!(move_with(&req, &|p| bin.take(p), &bin).receipt.is_none());
        std::fs::remove_dir_all(&base).ok();
    }

    const TWO_DAYS: Duration = Duration::from_secs(2 * 86_400);

    /// Runs `f` as if two days had passed: files can't be made to have arrived earlier.
    fn two_days_later<T>(f: impl FnOnce() -> T) -> T {
        fsutil::clock::moved_ahead(TWO_DAYS, f)
    }

    fn set_modified(path: &Path, when: SystemTime) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(when).unwrap();
    }

    /// A log written to again after the scan stays in the temporary folder, so it is not freed.
    #[test]
    fn what_stays_in_the_temporary_folder_is_not_counted_as_freed() {
        let base =
            std::env::temp_dir().join(format!("allclean-swept-freed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (home, temp) = (base.join("home"), base.join("tmp"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&temp).unwrap();
        let mb = 1_000_000;
        for name in ["old.bin", "app.log"] {
            std::fs::write(temp.join(name), vec![7u8; 2 * mb]).unwrap();
        }
        let scan_request = crate::ScanRequest {
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(temp.to_string_lossy().into_owned()),
            ..crate::ScanRequest::default()
        };
        let item = two_days_later(|| crate::scan(&scan_request, &mut |_| {}))
            .items
            .into_iter()
            .find(|i| Path::new(&i.path) == temp)
            .expect("temp folder");
        assert!(item.size >= 4 * mb as u64);

        // The app writes to its log again a moment before the clean.
        std::thread::sleep(Duration::from_secs(1));
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .open(temp.join("app.log"))
            .unwrap();
        std::io::Write::write_all(&mut log, b"more").unwrap();
        drop(log);
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: item.path.clone(),
                ..TrashTarget::default()
            }],
            permanent: true,
            home: scan_request.home.clone(),
            temp_dir: scan_request.temp_dir.clone(),
            ..TrashRequest::default()
        };
        // The clock moved so that old.bin arrived a day and half a second ago: old enough,
        // while the log written to a second after it is still too new.
        let almost_a_day = Duration::from_secs(86_400) - Duration::from_millis(500);
        let res = fsutil::clock::moved_ahead(almost_a_day, || move_to_trash(&req));
        assert!(temp.join("app.log").exists() && !temp.join("old.bin").exists());
        let freed = res.freed_bytes(&[(item.path.clone(), item.size)]);
        std::fs::remove_dir_all(&base).ok();
        assert!(
            (2 * mb as u64..3 * mb as u64).contains(&freed),
            "freed {freed}, only old.bin went"
        );
    }

    #[test]
    fn a_duplicate_goes_only_while_its_kept_copy_is_there() {
        let home = std::env::temp_dir().join(format!("allclean-dupe-kept-{}", std::process::id()));
        let downloads = home.join("Downloads");
        std::fs::create_dir_all(&downloads).unwrap();
        let copy = |name: &str, bytes: &[u8]| {
            let path = downloads.join(name);
            std::fs::write(&path, bytes).unwrap();
            path.to_string_lossy().into_owned()
        };
        let request = |path: &str, kept: &str| TrashRequest {
            items: vec![TrashTarget {
                path: path.into(),
                duplicate_of: Some(kept.into()),
                ..TrashTarget::default()
            }],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(home.join("other-temp").to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let (a, b) = (copy("a.zip", b"same"), copy("b.zip", b"same"));
        // The kept copy went from another page: the last one left stays too.
        std::fs::remove_file(&a).unwrap();
        assert_eq!(move_to_trash(&request(&b, &a)).refused, vec![b.clone()]);
        assert!(Path::new(&b).exists());
        // Changed since the list was made, or the very same file: no longer a copy.
        let c = copy("c.zip", b"different");
        assert_eq!(move_to_trash(&request(&b, &c)).refused, vec![b.clone()]);
        assert_eq!(move_to_trash(&request(&b, &b)).refused, vec![b.clone()]);
        // Still there: the duplicate goes.
        let d = copy("d.zip", b"same");
        assert_eq!(move_to_trash(&request(&b, &d)).done, vec![b.clone()]);
        assert!(Path::new(&d).exists());
        std::fs::remove_dir_all(&home).ok();
    }

    /// A TMPDIR set to the home folder must not turn the home folder into a temp sweep.
    #[test]
    fn a_temp_folder_set_to_the_home_folder_is_not_swept() {
        let home =
            std::env::temp_dir().join(format!("allclean-temp-is-home-{}", std::process::id()));
        std::fs::create_dir_all(home.join("Projects/site")).unwrap();
        std::fs::write(home.join("Projects/site/index.html"), b"x").unwrap();
        let home_text = home.to_string_lossy().into_owned();
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: home_text.clone(),
                ..TrashTarget::default()
            }],
            permanent: true,
            home: Some(home_text.clone()),
            temp_dir: Some(home_text.clone()),
            ..TrashRequest::default()
        };
        let res = two_days_later(|| move_to_trash(&req));
        assert_eq!(res.refused, vec![home_text]);
        assert!(home.join("Projects/site/index.html").exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn refuses_paths_outside_cleanable_places() {
        let req = TrashRequest {
            items: vec![
                TrashTarget {
                    path: "/definitely/not/here/allclean-test".into(),
                    ..TrashTarget::default()
                },
                TrashTarget {
                    path: fsutil::home().to_string_lossy().into_owned(),
                    ..TrashTarget::default()
                },
            ],
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert!(res.done.is_empty());
        assert_eq!(res.refused.len(), 2);
    }

    /// A home folder of its own with one cache folder in it, a cleanable place.
    fn home_with_cache(name: &str) -> (PathBuf, PathBuf, TrashRequest) {
        let home = std::env::temp_dir().join(format!("allclean-{name}-{}", std::process::id()));
        let cache = home.join("Library/Caches/com.example.reason");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("blob.bin"), b"x").unwrap();
        let request = TrashRequest {
            items: vec![TrashTarget {
                path: cache.to_string_lossy().into_owned(),
                ..TrashTarget::default()
            }],
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(home.join("other-temp").to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        (home, cache, request)
    }

    #[test]
    fn a_failed_move_says_why() {
        let (home, cache, request) = home_with_cache("reason-failed");
        let key = cache.to_string_lossy().into_owned();
        let bin = crate::receipts::tests::FakeBin::new(&home.join("bin"));
        for (kind, reason) in [
            (io::ErrorKind::ResourceBusy, FailReason::InUse),
            (io::ErrorKind::PermissionDenied, FailReason::NoPermission),
            (io::ErrorKind::Other, FailReason::Other),
        ] {
            let res = move_with(&request, &|_| Err(io::Error::from(kind)), &bin);
            assert_eq!(res.failed, vec![key.clone()]);
            assert_eq!(res.reasons.get(&key), Some(&reason), "{kind:?}");
        }
        assert!(cache.exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn a_refused_item_says_why() {
        let (home, cache, request) = home_with_cache("reason-refused");
        let key = |p: &Path| p.to_string_lossy().into_owned();
        let outside = home.join("Library/Keychains/keep.db");
        std::fs::create_dir_all(outside.parent().unwrap()).unwrap();
        std::fs::write(&outside, b"keep").unwrap();
        let copy = cache.join("copy.bin");
        std::fs::write(&copy, b"x").unwrap();
        let protected = TrashRequest {
            rules: vec![crate::model::Rule {
                kind: crate::model::RuleKind::Path,
                value: key(&cache),
                note: String::new(),
            }],
            ..request.clone()
        };
        let reason = |request: &TrashRequest, path: &Path| {
            move_to_trash(request).reasons.get(&key(path)).copied()
        };
        assert_eq!(reason(&protected, &cache), Some(FailReason::Protected));
        let elsewhere = TrashRequest {
            items: vec![TrashTarget {
                path: key(&outside),
                ..TrashTarget::default()
            }],
            ..request.clone()
        };
        assert_eq!(
            reason(&elsewhere, &outside),
            Some(FailReason::OutsidePlaces)
        );
        let orphan_copy = TrashRequest {
            items: vec![TrashTarget {
                path: key(&copy),
                duplicate_of: Some(key(&cache.join("gone.bin"))),
                ..TrashTarget::default()
            }],
            ..request.clone()
        };
        assert_eq!(reason(&orphan_copy, &copy), Some(FailReason::KeptCopyGone));
        assert!(cache.exists() && outside.exists() && copy.exists());
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn windows_codes_read_as_in_use_or_no_permission() {
        assert_eq!(windows_error_kind(0x8007_0020), io::ErrorKind::ResourceBusy);
        assert_eq!(windows_error_kind(0x8027_0027), io::ErrorKind::ResourceBusy);
        assert_eq!(
            windows_error_kind(0x8007_0005),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(windows_error_kind(0x8027_0001), io::ErrorKind::Other);
    }

    #[test]
    fn reasons_travel_as_words_and_older_results_still_read() {
        let mut result = TrashResult::default();
        result.reasons.insert("/x".into(), FailReason::NoPermission);
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire["reasons"]["/x"], "noPermission");
        let older: TrashResult = serde_json::from_str(r#"{"done":[],"failed":["/x"]}"#).unwrap();
        assert!(older.reasons.is_empty());
    }
}
