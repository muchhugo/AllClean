//! Volumes, the disk map, duplicates and cleaning inside other disks, through the C functions.

use std::ffi::{CStr, CString, c_char};

use std::fs;
use std::path::PathBuf;

use allclean_engine::ffi::{allclean_free_string, allclean_list_volumes, allclean_move_to_trash};

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("allclean-disk-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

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

#[test]
fn a_folder_that_is_not_a_mounted_disk_never_opens_up() {
    let base = sandbox("fake-volume");
    let fake_disk = base.join("disk");
    let file = fake_disk.join("old-backup.zip");
    fs::create_dir_all(&fake_disk).unwrap();
    fs::write(&file, b"keep me").unwrap();
    let request = serde_json::json!({
        "items": [{ "path": file.to_string_lossy() }],
        "permanent": true,
        "volumes": [fake_disk.to_string_lossy(), "/", "relative", ""],
        "home": base.join("home").to_string_lossy(),
        "tempDir": base.join("tmp").to_string_lossy(),
    });
    let value = call_plain(allclean_move_to_trash, &request.to_string());
    assert_eq!(value["refused"][0], file.to_string_lossy().as_ref());
    assert!(value["done"].as_array().unwrap().is_empty());
    assert!(file.exists());
    let _ = fs::remove_dir_all(&base);
}
