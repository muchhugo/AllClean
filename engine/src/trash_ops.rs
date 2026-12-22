use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use crate::catalog::{self, Roots};
use crate::fsutil;
use crate::git;
use crate::guard::Guard;
use crate::model::{TrashRequest, TrashResult};
use crate::options::Exclusions;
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

/// Moves each item to the Trash (the Recycle Bin on Windows), or deletes it for good when the
/// request says so. Items the guard does not allow are refused and left in place either way.
/// Afterwards, tells git about worktrees that are gone.
pub fn move_to_trash(request: &TrashRequest) -> TrashResult {
    let ctx = context();
    let roots = roots_for(request);
    let guard = guard_for(request, &roots);
    let swept = catalog::swept_places(&roots);
    let mut result = TrashResult::default();
    let mut repos: BTreeSet<PathBuf> = BTreeSet::new();
    for item in &request.items {
        let path = Path::new(&item.path);
        if item.path.is_empty() {
            continue;
        }
        // A folder cleaned from the inside, like the temporary folder: the folder stays,
        // and entries in use or not ours are skipped without making the clean fail.
        if let Some(place) = catalog::swept_place(&swept, path) {
            if guard.is_protected(path) {
                result.refused.push(item.path.clone());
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
                    ctx.delete(p).map_err(std::io::Error::other)
                }
            };
            let outcome = sweep::clean(path, &place.sweep, &|p| guard.allows(p), &remove);
            result.skipped += outcome.skipped;
            result.skipped_bytes += outcome.kept_bytes;
            result
                .swept_bytes
                .insert(item.path.clone(), outcome.removed_bytes);
            result.done.push(item.path.clone());
            continue;
        }
        if !guard.allows(path) {
            result.refused.push(item.path.clone());
            continue;
        }
        let removed = !is_missing(path)
            && if request.permanent {
                delete_for_good(path).is_ok()
            } else {
                ctx.delete(path).is_ok()
            };
        if removed {
            result.done.push(item.path.clone());
        } else if is_missing(path) {
            result.missing.push(item.path.clone());
        } else {
            result.failed.push(item.path.clone());
            continue;
        }
        // A worktree folder deleted outside the app still needs git to forget it.
        if let Some(repo) = &item.git_repo {
            repos.insert(PathBuf::from(repo));
        }
    }
    for repo in repos {
        git::prune(&repo);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TrashTarget;

    #[test]
    fn missing_items_do_not_count_as_cleaned() {
        let home = std::env::temp_dir().join(format!("allclean-trash-{}", std::process::id()));
        let missing = home.join("Downloads/not-here-allclean-test");
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: missing.to_string_lossy().into_owned(),
                git_repo: None,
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

    #[test]
    fn a_worktree_already_gone_is_still_pruned() {
        let home = std::env::temp_dir().join(format!("allclean-gone-wt-{}", std::process::id()));
        let repo = home.join("Projects/app");
        let worktree = home.join("Projects/app-feature");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(status.status.success(), "git {args:?} failed");
            String::from_utf8_lossy(&status.stdout).into_owned()
        };
        git(&["init", "-q"]);
        git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "feature",
            &worktree.to_string_lossy(),
        ]);
        std::fs::remove_dir_all(&worktree).unwrap();

        let req = TrashRequest {
            items: vec![TrashTarget {
                path: worktree.to_string_lossy().into_owned(),
                git_repo: Some(repo.to_string_lossy().into_owned()),
            }],
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(home.join("other-temp").to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert_eq!(res.missing, vec![worktree.to_string_lossy().into_owned()]);
        assert!(!git(&["worktree", "list", "--porcelain"]).contains("app-feature"));
        let _ = std::fs::remove_dir_all(&home);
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
            git_repo: None,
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
                git_repo: None,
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
        let two_days_ago =
            std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
        for old in ["old-job/setup.tmp", "old.log"] {
            let file = std::fs::File::options()
                .write(true)
                .open(temp.join(old))
                .unwrap();
            file.set_modified(two_days_ago).unwrap();
        }
        #[cfg(unix)]
        std::fs::File::open(temp.join("old-job"))
            .unwrap()
            .set_modified(two_days_ago)
            .unwrap();

        let req = TrashRequest {
            items: vec![TrashTarget {
                path: temp.to_string_lossy().into_owned(),
                git_repo: None,
            }],
            permanent: true,
            home: Some(home.to_string_lossy().into_owned()),
            temp_dir: Some(temp.to_string_lossy().into_owned()),
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert_eq!(res.done, vec![temp.to_string_lossy().into_owned()]);
        assert!(res.failed.is_empty() && res.refused.is_empty());
        assert!(temp.exists(), "the folder itself stays");
        assert!(!temp.join("old.log").exists());
        assert!(temp.join("new.tmp").exists(), "too new to go");
        #[cfg(unix)]
        {
            assert!(!temp.join("old-job").exists());
            assert_eq!(res.skipped, 1);
        }
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn refuses_paths_outside_cleanable_places() {
        let req = TrashRequest {
            items: vec![
                TrashTarget {
                    path: "/definitely/not/here/allclean-test".into(),
                    git_repo: None,
                },
                TrashTarget {
                    path: fsutil::home().to_string_lossy().into_owned(),
                    git_repo: None,
                },
            ],
            ..TrashRequest::default()
        };
        let res = move_to_trash(&req);
        assert!(res.done.is_empty());
        assert_eq!(res.refused.len(), 2);
    }
}
