//! Volumes, the disk map, duplicates and cleaning inside other disks, through the C functions.

use std::ffi::{CStr, CString, c_char};

use allclean_engine::ffi::{allclean_free_string, allclean_list_volumes};

/// Calls a one-argument C function with `json` and reads its answer back.
fn call_plain(
    f: unsafe extern "C" fn(*const c_char) -> *mut c_char,
    json: &str,
) -> serde_json::Value {
    let input = CString::new(json).unwrap();
    unsafe {
        let out = f(input.as_ptr());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    }
}

#[test]
fn volumes_through_ffi() {
    let value = call_plain(allclean_list_volumes, r#"{"lang":"pt"}"#);
    let volumes = value["volumes"].as_array().expect("a list of volumes");
    for v in volumes {
        assert!(v["name"].is_string());
        assert!(v["path"].is_string());
        assert!(v["totalBytes"].as_u64().unwrap() >= v["freeBytes"].as_u64().unwrap());
        assert!(v["isSystem"].is_boolean());
        assert!(v["isRemovableOrExternal"].is_boolean());
    }
    assert!(volumes.iter().filter(|v| v["isSystem"] == true).count() <= 1);
    let bad = call_plain(allclean_list_volumes, "{not json");
    assert!(bad["error"].is_string());
}
