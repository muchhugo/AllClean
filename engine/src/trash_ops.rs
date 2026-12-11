use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::fsutil;
use crate::git;
use crate::model::{TrashRequest, TrashResult};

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

/// Moves each item to the Trash (the Recycle Bin on Windows). Nothing is deleted for good.
/// Afterwards, tells git about worktrees that are gone.
pub fn move_to_trash(request: &TrashRequest) -> TrashResult {
    let ctx = context();
    let mut result = TrashResult::default();
    let mut repos: BTreeSet<PathBuf> = BTreeSet::new();
    for item in &request.items {
        let path = Path::new(&item.path);
        if item.path.is_empty() {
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
        let req = TrashRequest {
            items: vec![TrashTarget {
                path: "/definitely/not/here/allclean-test".into(),
                git_repo: None,
            }],
        };
        let res = move_to_trash(&req);
        assert_eq!(res.done.len(), 1);
        assert!(res.failed.is_empty());
    }
}
