use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::fsutil;
use crate::git;
use crate::guard::Guard;
use crate::model::{TrashRequest, TrashResult};
use crate::options::Exclusions;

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

fn guard_for(request: &TrashRequest) -> Guard {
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
    Guard::new(Exclusions::new(&request.rules, &home), &home, &temp)
}

/// Moves each item to the Trash (the Recycle Bin on Windows). Nothing is deleted for good.
/// Items the guard does not allow are refused and left in place.
/// Afterwards, tells git about worktrees that are gone.
pub fn move_to_trash(request: &TrashRequest) -> TrashResult {
    let ctx = context();
    let guard = guard_for(request);
    let mut result = TrashResult::default();
    let mut repos: BTreeSet<PathBuf> = BTreeSet::new();
    for item in &request.items {
        let path = Path::new(&item.path);
        if item.path.is_empty() {
            continue;
        }
        if !guard.allows(path) {
            result.refused.push(item.path.clone());
            continue;
        }
        let ok = match ctx.delete(path) {
            Ok(()) => true,
            Err(_) => !fsutil::exists(path),
        };
        if ok {
            result.done.push(item.path.clone());
            if let Some(repo) = &item.git_repo {
                repos.insert(PathBuf::from(repo));
            }
        } else {
            result.failed.push(item.path.clone());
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
    fn missing_items_count_as_done() {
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
        let res = move_to_trash(&req);
        assert_eq!(res.done.len(), 1);
        assert!(res.failed.is_empty() && res.refused.is_empty());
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
