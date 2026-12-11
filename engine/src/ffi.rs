//! C functions the interfaces call. Data goes in and out as JSON text.
//!
//! Every returned string must be given back with [`allclean_free_string`].

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Serialize;

use crate::catalog;
use crate::l10n::Lang;
use crate::model::{Defaults, ScanRequest, TrashRequest};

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
        let mut report = |message: &str| {
            if let Some(cb) = progress
                && let Ok(c) = CString::new(message.replace('\0', ""))
            {
                cb(c.as_ptr(), context);
            }
        };
        let result = crate::scan(&request, &mut report);
        Ok(to_c(&result))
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
