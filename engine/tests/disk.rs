//! Volumes, the disk map, duplicates and cleaning inside other disks, through the C functions.

use std::ffi::{CStr, CString, c_char};

use std::fs;
use std::path::PathBuf;

use allclean_engine::ffi::{
    CancelToken, ProgressFn, allclean_cancel_token_cancel, allclean_cancel_token_free,
    allclean_cancel_token_new, allclean_disk_map, allclean_find_duplicates,
    allclean_find_large_files, allclean_free_string, allclean_list_volumes, allclean_move_to_trash,
};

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

/// Calls a C function that takes a request and a progress callback.
fn call_with_progress(
    f: unsafe extern "C" fn(*const c_char, ProgressFn, *mut std::ffi::c_void) -> *mut c_char,
    json: &str,
) -> serde_json::Value {
    let input = CString::new(json).unwrap();
    unsafe {
        let out = f(input.as_ptr(), None, std::ptr::null_mut());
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

#[test]
fn large_files_with_a_root_and_an_age() {
    let home = sandbox("large-root");
    let installer = home.join("Downloads/setup.msi");
    fs::create_dir_all(installer.parent().unwrap()).unwrap();
    fs::write(&installer, vec![1u8; 2_000_000]).unwrap();
    let request = |extra: serde_json::Value| {
        let mut base = serde_json::json!({
            "home": home.to_string_lossy(),
            "minSizeBytes": 1_000_000,
        });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        base.to_string()
    };
    let found = call_with_progress(allclean_find_large_files, &request(serde_json::json!({})));
    assert_eq!(found["items"][0]["kind"], "appOrInstaller");
    assert!(found["items"][0]["modified"].is_number());

    let elsewhere = serde_json::json!({ "root": home.join("Downloads").to_string_lossy() });
    let refused = call_with_progress(allclean_find_large_files, &request(elsewhere));
    assert_eq!(refused["items"].as_array().unwrap().len(), 0);

    let too_new = call_with_progress(
        allclean_find_large_files,
        &request(serde_json::json!({ "minAgeDays": 30 })),
    );
    assert_eq!(too_new["items"].as_array().unwrap().len(), 0);
    let _ = fs::remove_dir_all(&home);
}

type CancellableFn = unsafe extern "C" fn(
    *const c_char,
    ProgressFn,
    *mut std::ffi::c_void,
    *const CancelToken,
) -> *mut c_char;

/// Calls a cancellable C function, with the token already cancelled when `cancel` is true.
fn call_cancellable(f: CancellableFn, json: &str, cancel: bool) -> serde_json::Value {
    let input = CString::new(json).unwrap();
    unsafe {
        let token = allclean_cancel_token_new();
        if cancel {
            allclean_cancel_token_cancel(token);
        }
        let out = f(input.as_ptr(), None, std::ptr::null_mut(), token);
        allclean_cancel_token_free(token);
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    }
}

#[test]
fn disk_map_through_ffi() {
    let home = sandbox("map");
    fs::create_dir_all(home.join("Videos")).unwrap();
    fs::write(home.join("Videos/clip.mp4"), vec![1u8; 300_000]).unwrap();
    fs::write(home.join("notes.txt"), b"hi").unwrap();
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "tempDir": home.join("tmp").to_string_lossy(),
        "maxDepth": 2,
        "minShare": 0.0,
    })
    .to_string();
    let value = call_cancellable(allclean_disk_map, &request, false);
    let root = &value["root"];
    assert_eq!(root["isDir"], true);
    assert_eq!(root["children"][0]["name"], "Videos");
    assert_eq!(root["children"][0]["protected"], true);
    assert_eq!(root["children"][0]["children"][0]["name"], "clip.mp4");
    assert!(root["children"][0]["children"][0]["otherCount"].is_null());
    assert_eq!(value["skippedFolders"], 0);
    assert_eq!(value["cancelled"], false);

    let stopped = call_cancellable(allclean_disk_map, &request, true);
    assert_eq!(stopped["cancelled"], true);
    assert!(stopped["root"].is_null());

    let bad = call_cancellable(allclean_disk_map, "{not json", false);
    assert!(bad["error"].is_string());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn duplicates_through_ffi() {
    let home = sandbox("dups");
    let data = vec![7u8; 1_500_000];
    for rel in ["Downloads/song.flac", "Music/song.flac"] {
        let path = home.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &data).unwrap();
    }
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "tempDir": home.join("tmp").to_string_lossy(),
    })
    .to_string();
    let value = call_cancellable(allclean_find_duplicates, &request, false);
    let group = &value["groups"][0];
    assert_eq!(group["size"], 1_500_000);
    assert_eq!(group["wasted"], 1_500_000);
    assert_eq!(group["files"][0]["keep"], true);
    assert!(
        group["files"][0]["path"]
            .as_str()
            .unwrap()
            .contains("Music")
    );
    assert_eq!(group["files"][1]["keep"], false);
    assert_eq!(group["files"][1]["protected"], false);
    assert!(group["files"][1]["modified"].is_number());
    assert_eq!(value["wastedBytes"], 1_500_000);
    assert_eq!(value["truncated"], false);

    let stopped = call_cancellable(allclean_find_duplicates, &request, true);
    assert_eq!(stopped["cancelled"], true);
    assert_eq!(stopped["groups"].as_array().unwrap().len(), 0);

    let bad = call_cancellable(allclean_find_duplicates, "{not json", false);
    assert!(bad["error"].is_string());
    let _ = fs::remove_dir_all(&home);
}
