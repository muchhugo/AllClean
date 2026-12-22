//! C functions the interfaces call. Data goes in and out as JSON text.
//!
//! Every returned string must be given back with [`allclean_free_string`].

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::branches::{BranchesRequest, DeleteBranchesRequest};
use crate::catalog;
use crate::l10n::Lang;
use crate::model::{AppsRequest, Defaults, LargeFilesRequest, ScanRequest, TrashRequest};
use crate::model::{DiskMapRequest, DuplicatesRequest, VolumesRequest};
use crate::model::{EmptyFolderRequest, SystemRemovalRequest, UnloadAgentsRequest};
use crate::receipts::ReceiptRequest;
use crate::review::ReviewRequest;
use crate::space_watch::WatchRequest;
use crate::startup::{SetStartupRequest, StartupRequest};
use crate::trashes::{EmptyTrashesRequest, TrashesRequest};

/// Called with a short path while a scan runs, on the scanning thread.
pub type ProgressFn = Option<extern "C" fn(message: *const c_char, context: *mut c_void)>;

fn to_c<T: Serialize>(value: &T) -> *mut c_char {
    let text = serde_json::to_string(value).unwrap_or_else(|e| error_json(&e.to_string()));
    into_c(text)
}

fn into_c(text: String) -> *mut c_char {
    CString::new(text.replace('\0', ""))
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

fn error_json(message: &str) -> String {
    serde_json::json!({ "error": message }).to_string()
}

unsafe fn read(input: *const c_char) -> Result<String, String> {
    if input.is_null() {
        return Err("empty input".into());
    }
    unsafe { CStr::from_ptr(input) }
        .to_str()
        .map(str::to_owned)
        .map_err(|e| e.to_string())
}

fn reporter(progress: ProgressFn, context: *mut c_void) -> impl FnMut(&str) {
    move |message: &str| {
        if let Some(cb) = progress
            && let Ok(c) = CString::new(message.replace('\0', ""))
        {
            cb(c.as_ptr(), context);
        }
    }
}

fn guarded(f: impl FnOnce() -> Result<*mut c_char, String>) -> *mut c_char {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(ptr)) => ptr,
        Ok(Err(message)) => into_c(error_json(&message)),
        Err(_) => into_c(error_json("the engine stopped unexpectedly")),
    }
}

/// Scans the disk. `request_json` is a ScanRequest. Returns a ScanResult, or `{"error": "..."}`.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_scan(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: ScanRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        Ok(to_c(&crate::scan(&request, &mut report)))
    })
}

/// A flag the interface sets to stop a running scan. Make one with
/// [`allclean_cancel_token_new`] and give it back with [`allclean_cancel_token_free`]
/// only after the scan that uses it has returned.
pub struct CancelToken(AtomicBool);

/// Makes a new, unset cancel token.
#[unsafe(no_mangle)]
pub extern "C" fn allclean_cancel_token_new() -> *mut CancelToken {
    Box::into_raw(Box::new(CancelToken(AtomicBool::new(false))))
}

/// Asks the scan that uses `token` to stop. Safe to call from any thread, any number of times.
///
/// # Safety
/// `token` must come from [`allclean_cancel_token_new`] and not be freed yet, or be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_cancel_token_cancel(token: *const CancelToken) {
    if let Some(token) = unsafe { token.as_ref() } {
        token.0.store(true, Ordering::Relaxed);
    }
}

/// Frees a cancel token.
///
/// # Safety
/// `token` must come from [`allclean_cancel_token_new`], be freed once, and no scan may still use it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_cancel_token_free(token: *mut CancelToken) {
    if !token.is_null() {
        drop(unsafe { Box::from_raw(token) });
    }
}

/// Same as [`allclean_scan`], but stops soon after `token` is cancelled. The result then has
/// `"cancelled": true` and no items. A null `token` means the scan can't be stopped.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
/// `token` must stay alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_scan_cancellable(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
    token: *const CancelToken,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: ScanRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        let never = AtomicBool::new(false);
        let flag = unsafe { token.as_ref() }.map_or(&never, |t| &t.0);
        Ok(to_c(&crate::scan_cancellable(&request, &mut report, flag)))
    })
}

/// Lists installed apps with their leftovers. `request_json` is an AppsRequest. Returns an AppsResult.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_list_apps(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: AppsRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        Ok(to_c(&crate::list_apps(&request, &mut report)))
    })
}

/// Same as [`allclean_list_apps`], but stops soon after `token` is cancelled. The result then
/// has `"cancelled": true` and no apps. A null `token` means the listing can't be stopped.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
/// `token` must stay alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_list_apps_cancellable(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
    token: *const CancelToken,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: AppsRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        let never = AtomicBool::new(false);
        let flag = unsafe { token.as_ref() }.map_or(&never, |t| &t.0);
        Ok(to_c(&crate::uninstaller::list_apps_cancellable(
            &request,
            &mut report,
            flag,
        )))
    })
}

/// Removes what an app left outside the home folder (launch daemons, helper tools, its folder
/// in /Library/Application Support, receipts) behind one administrator password prompt.
/// `request_json` is a SystemRemovalRequest. Returns a SystemRemovalResult. Each item must
/// still be one the uninstaller finds for that app, or it stays. Blocks until the person
/// answers the prompt, so call it off the main thread.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_remove_system_leftovers(
    request_json: *const c_char,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: SystemRemovalRequest =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::uninstaller::remove_system_leftovers(&request)))
    })
}

/// Stops the person's launch agents among the given files in ~/Library/LaunchAgents, before
/// an uninstall moves them to the Trash. `request_json` is an UnloadAgentsRequest. Returns an
/// UnloadAgentsResult.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_unload_launch_agents(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: UnloadAgentsRequest =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::uninstaller::unload_launch_agents(&request)))
    })
}

/// Removes the folder an uninstalled app sat in (like /Applications/Adobe X) once it holds
/// nothing but a .DS_Store. `request_json` is an EmptyFolderRequest. Returns an
/// EmptyFolderResult.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_remove_empty_app_folder(
    request_json: *const c_char,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: EmptyFolderRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::uninstaller::remove_empty_app_folder(&request)))
    })
}

/// Finds big files in the home folder, or on another mounted disk given as `root`.
/// `request_json` is a LargeFilesRequest. Returns a LargeFilesResult.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_find_large_files(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: LargeFilesRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        Ok(to_c(&crate::find_large_files(&request, &mut report)))
    })
}

/// Moves items to the Trash. `request_json` is a TrashRequest. Returns a TrashResult.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_move_to_trash(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: TrashRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::move_to_trash(&request)))
    })
}

/// Empties from the Trash only what one cleanup moved there. `request_json` is a
/// ReceiptRequest with the receipt a TrashResult gave. Returns a ReceiptOutcome.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_empty_from_trash(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: ReceiptRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::empty_from_trash(request.receipt)))
    })
}

/// Puts back where they were the items one cleanup moved to the Trash. `request_json` is a
/// ReceiptRequest. Returns a ReceiptOutcome.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_put_back(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: ReceiptRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::put_back(request.receipt)))
    })
}

/// What a check from the menu bar should post: a low space alert (once per episode) or a
/// reminder to scan. `request_json` is a WatchRequest. Returns a WatchVerdict. Only reads
/// the numbers given: it never scans or cleans.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_watch(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: WatchRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::space_watch::check(&request)))
    })
}

/// Starting "never delete" rules and project folders for this system. `lang` is a tag like "pt-BR".
///
/// # Safety
/// `lang` must be a valid C string or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_defaults(lang: *const c_char) -> *mut c_char {
    guarded(|| {
        let lang = unsafe { read(lang) }
            .map(|t| Lang::from_tag(&t))
            .unwrap_or_default();
        Ok(to_c(&Defaults {
            rules: catalog::default_rules(lang),
            dev_roots: catalog::default_dev_roots(),
        }))
    })
}

/// True when the app can read protected folders (Full Disk Access on a Mac).
#[unsafe(no_mangle)]
pub extern "C" fn allclean_has_full_disk_access() -> bool {
    catch_unwind(crate::has_full_disk_access).unwrap_or(false)
}

/// The engine's version, like "0.1.0".
#[unsafe(no_mangle)]
pub extern "C" fn allclean_engine_version() -> *mut c_char {
    into_c(env!("CARGO_PKG_VERSION").to_string())
}

/// Frees a string returned by any function above.
///
/// # Safety
/// `s` must come from this library and be freed only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_free_string(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}

/// Lists the mounted disks. `request_json` is a VolumesRequest. Returns a VolumesResult,
/// or `{"error": "..."}`. Only reads.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_list_volumes(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: VolumesRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::list_volumes(&request)))
    })
}

/// Maps where the space goes under the home folder or another mounted disk, like a space
/// lens. `request_json` is a DiskMapRequest. Returns a DiskMapResult, or `{"error": "..."}`.
/// Stops soon after `token` is cancelled; the result then has `"cancelled": true` and no
/// tree. A null `token` means the map can't be stopped. Only reads.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
/// `token` must stay alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_disk_map(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
    token: *const CancelToken,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: DiskMapRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        let never = AtomicBool::new(false);
        let flag = unsafe { token.as_ref() }.map_or(&never, |t| &t.0);
        Ok(to_c(&crate::disk_map_cancellable(
            &request,
            &mut report,
            flag,
        )))
    })
}

/// Finds files with exactly the same contents under the home folder or another mounted disk.
/// `request_json` is a DuplicatesRequest. Returns a DuplicatesResult, or `{"error": "..."}`.
/// Stops soon after `token` is cancelled; the result then has `"cancelled": true` and no
/// groups. A null `token` means the search can't be stopped. Only reads.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
/// `token` must stay alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_find_duplicates(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
    token: *const CancelToken,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: DuplicatesRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        let never = AtomicBool::new(false);
        let flag = unsafe { token.as_ref() }.map_or(&never, |t| &t.0);
        Ok(to_c(&crate::find_duplicates_cancellable(
            &request,
            &mut report,
            flag,
        )))
    })
}

/// Lists the Trash folders (Recycle Bins on Windows) with size and item count.
/// `request_json` is a TrashesRequest. Returns a TrashesResult, or `{"error": "..."}`.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_list_trashes(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: TrashesRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::list_trashes(&request)))
    })
}

/// Empties the chosen Trash folders for good. `request_json` is an EmptyTrashesRequest whose
/// ids come from [`allclean_list_trashes`]; any other id is refused. Returns an EmptyTrashesResult.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_empty_trashes(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: EmptyTrashesRequest =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::empty_trashes(&request)))
    })
}

/// Lists what starts with the computer. `request_json` is a StartupRequest.
/// Returns a StartupResult, or `{"error": "..."}`.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_list_startup(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: StartupRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::list_startup(&request)))
    })
}

/// Turns one startup item on or off, reversibly. `request_json` is a SetStartupRequest whose
/// id comes from [`allclean_list_startup`]. Returns a SetStartupResult.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_set_startup(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: SetStartupRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::set_startup(&request)))
    })
}

/// Lists local git branches and linked worktrees in the project folders.
/// `request_json` is a BranchesRequest. Returns a BranchesResult, or `{"error": "..."}`.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_list_branches(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: BranchesRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::list_branches(&request)))
    })
}

/// Deletes merged branches with `git branch -d`. `request_json` is a DeleteBranchesRequest;
/// each branch is checked again against a fresh listing first. Returns a DeleteBranchesResult.
///
/// # Safety
/// `request_json` must be a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_delete_branches(request_json: *const c_char) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: DeleteBranchesRequest =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(to_c(&crate::delete_branches(&request)))
    })
}

/// Short summaries of what the tools would find in the home folder, for the overview's
/// "More to review": large files, repeated copies, merged branches and idle worktrees, and
/// the biggest folders. `request_json` is a ReviewRequest; its `steps` choose which ones.
/// Returns a ReviewSummary, or `{"error": "..."}`. Each step stops when its time budget runs
/// out and then gives no summary. Stops soon after `token` is cancelled; the result then has
/// `"cancelled": true`. A null `token` means it can't be stopped early. Only reads.
///
/// # Safety
/// `request_json` must be a valid C string. `token` must stay alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_review_summary(
    request_json: *const c_char,
    token: *const CancelToken,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: ReviewRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let never = AtomicBool::new(false);
        let flag = unsafe { token.as_ref() }.map_or(&never, |t| &t.0);
        Ok(to_c(&crate::review_summary(&request, flag)))
    })
}

/// The full lists behind the review: large files, repeated copies, and git branches and
/// worktrees, in the home folder and the project folders, with the settings the tool pages
/// use. `request_json` is a ReviewRequest; its `steps` choose which lists. Returns a
/// ReviewFindings, or `{"error": "..."}`. Each step stops when its time budget runs out, and
/// is then listed in `timedOut` with no list. Reports the place being read through
/// `progress`. Stops soon after `token` is cancelled; the result then has `"cancelled": true`.
/// A null `token` means it can't be stopped early. Only reads.
///
/// # Safety
/// `request_json` must be a valid C string. `context` is passed back to `progress` as is.
/// `token` must stay alive until this call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allclean_review_findings(
    request_json: *const c_char,
    progress: ProgressFn,
    context: *mut c_void,
    token: *const CancelToken,
) -> *mut c_char {
    guarded(|| {
        let text = unsafe { read(request_json) }?;
        let request: ReviewRequest = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut report = reporter(progress, context);
        let never = AtomicBool::new(false);
        let flag = unsafe { token.as_ref() }.map_or(&never, |t| &t.0);
        Ok(to_c(&crate::review_findings(&request, &mut report, flag)))
    })
}
