use std::ffi::{CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};

use allclean_engine::ffi::{allclean_find_large_files, allclean_free_string, allclean_list_apps};

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("allclean-tools-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![1u8; bytes]).unwrap();
}

fn call(
    f: unsafe extern "C" fn(
        *const std::ffi::c_char,
        allclean_engine::ffi::ProgressFn,
        *mut std::ffi::c_void,
    ) -> *mut std::ffi::c_char,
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
fn large_files_through_ffi() {
    let home = sandbox("large");
    write(&home.join("Downloads/backup.zip"), 2_000_000);
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "minSizeBytes": 1_000_000,
    });
    let value = call(allclean_find_large_files, &request.to_string());
    assert_eq!(value["items"][0]["name"], "backup.zip");
    assert_eq!(value["items"][0]["kind"], "archive");
    assert_eq!(value["items"][0]["protected"], false);
    let bad = call(allclean_find_large_files, "{not json");
    assert!(bad["error"].is_string());
    let _ = fs::remove_dir_all(&home);
}

#[cfg(target_os = "macos")]
fn fake_app(dir: &Path, name: &str, id: &str) {
    let contents = dir.join(format!("{name}.app/Contents"));
    write(&contents.join("MacOS/bin"), 50_000);
    fs::write(
        contents.join("Info.plist"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{id}</string>
<key>CFBundleName</key><string>{name}</string>
<key>CFBundleShortVersionString</key><string>2.1</string>
</dict></plist>"#
        ),
    )
    .unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn apps_with_their_leftovers() {
    let base = sandbox("apps");
    let home = base.join("home");
    let apps = base.join("Applications");
    fake_app(&apps, "Sketchpad", "com.example.sketchpad");
    fake_app(&apps, "Finder Helper", "com.apple.findertool");
    fake_app(&apps, "AllClean", "io.github.muchhugo.allclean");
    let lib = home.join("Library");
    write(
        &lib.join("Application Support/com.example.sketchpad/data.db"),
        30_000,
    );
    write(&lib.join("Caches/Sketchpad/cache.bin"), 30_000);
    write(
        &lib.join("Application Support/com.example.sketchpad/Code Cache/js.bin"),
        30_000,
    );
    write(&lib.join("Preferences/com.example.sketchpad.plist"), 1_000);
    write(
        &lib.join("Preferences/com.example.sketchpadpro.plist"),
        1_000,
    );
    write(&lib.join("Application Support/Other/data.db"), 30_000);
    write(
        &lib.join("Preferences/ByHost/com.example.sketchpad.0A1B-2C3D.plist"),
        1_000,
    );
    write(
        &lib.join("Preferences/ByHost/com.example.sketchpad.beta.0A1B-2C3D.plist"),
        1_000,
    );

    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "appDirs": [apps.to_string_lossy()],
        "ownBundleId": "io.github.muchhugo.allclean",
    });
    let value = call(allclean_list_apps, &request.to_string());
    let list = value["apps"].as_array().unwrap();
    assert_eq!(list.len(), 1, "{value}");
    assert_eq!(list[0]["bundleId"], "com.example.sketchpad");
    assert_eq!(list[0]["version"], "2.1");
    let leftovers: Vec<String> = list[0]["leftovers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            l["path"]
                .as_str()
                .unwrap()
                .replace(&lib.to_string_lossy().into_owned(), "~")
        })
        .collect();
    assert_eq!(leftovers.len(), 4, "{leftovers:?}");
    assert!(
        !leftovers
            .iter()
            .any(|p| p.contains("sketchpadpro") || p.contains("Other") || p.contains(".beta."))
    );
    // Each leftover says what it holds, and the caches, nested ones included, are listed apart.
    let kind_of = |end: &str| {
        list[0]["leftovers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["path"].as_str().unwrap().ends_with(end))
            .map(|l| l["kind"].as_str().unwrap().to_string())
    };
    assert_eq!(kind_of("Caches/Sketchpad").as_deref(), Some("cache"));
    assert_eq!(
        kind_of("com.example.sketchpad.plist").as_deref(),
        Some("settings")
    );
    assert_eq!(
        kind_of("Application Support/com.example.sketchpad").as_deref(),
        Some("data")
    );
    // A folder named after the bundle id is sure. One named like the app is marked, so the
    // app asks before it goes.
    let matched_by = |end: &str| {
        list[0]["leftovers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["path"].as_str().unwrap().ends_with(end))
            .map(|l| l["matchedBy"].as_str().unwrap().to_string())
    };
    assert_eq!(matched_by("Caches/Sketchpad").as_deref(), Some("name"));
    assert_eq!(
        matched_by("Application Support/com.example.sketchpad").as_deref(),
        Some("bundleId")
    );
    let caches: Vec<&str> = list[0]["caches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["path"].as_str().unwrap())
        .collect();
    assert_eq!(caches.len(), 2, "{caches:?}");
    assert!(caches.iter().any(|c| c.ends_with("Caches/Sketchpad")));
    assert!(
        caches
            .iter()
            .any(|c| c.ends_with("com.example.sketchpad/Code Cache"))
    );
    assert!(list[0]["cacheSize"].as_u64().unwrap() >= 60_000);

    // A second copy of the app shares its data, so neither copy offers it.
    let copies = base.join("More");
    fake_app(&copies, "Sketchpad", "com.example.sketchpad");
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "appDirs": [apps.to_string_lossy(), copies.to_string_lossy()],
        "ownBundleId": "io.github.muchhugo.allclean",
    });
    let value = call(allclean_list_apps, &request.to_string());
    let list = value["apps"].as_array().unwrap();
    assert_eq!(list.len(), 2, "{value}");
    assert!(
        list.iter()
            .all(|a| a["leftovers"].as_array().unwrap().is_empty()),
        "{value}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[cfg(target_os = "macos")]
#[test]
fn apps_with_odd_bundle_ids_are_listed_and_apple_apps_count_as_owners() {
    let base = sandbox("apps-ids");
    let home = base.join("home");
    let apps = base.join("Applications");
    let system = base.join("System");
    fake_app(&apps, "Mine", "com.example.my_app");
    fake_app(&apps, "Chess", "com.acme.chess");
    fake_app(&system, "Chess", "com.apple.Chess");
    let plain = apps.join("No Id.app/Contents");
    write(&plain.join("MacOS/bin"), 1_000);
    fs::write(
        plain.join("Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleName</key><string>No Id</string></dict></plist>"#,
    )
    .unwrap();
    write(&home.join("Library/Application Support/Chess/games"), 1_000);
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "appDirs": [apps.to_string_lossy()],
        "systemAppDirs": [system.to_string_lossy()],
    });
    let value = call(allclean_list_apps, &request.to_string());
    let list = value["apps"].as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|a| a["name"].as_str().unwrap()).collect();
    assert_eq!(list.len(), 3, "{value}");
    assert!(
        names.contains(&"Mine") && names.contains(&"No Id"),
        "{value}"
    );
    let chess = list.iter().find(|a| a["name"] == "Chess").unwrap();
    assert!(chess["leftovers"].as_array().unwrap().is_empty(), "{value}");
    let _ = fs::remove_dir_all(&base);
}

#[cfg(not(target_os = "macos"))]
#[test]
fn apps_are_not_listed_outside_macos_yet() {
    let value = call(allclean_list_apps, "{}");
    assert_eq!(value["supported"], false);
    assert_eq!(value["apps"].as_array().unwrap().len(), 0);
}

#[test]
fn a_cancelled_app_listing_returns_nothing() {
    use allclean_engine::ffi::{
        allclean_cancel_token_cancel, allclean_cancel_token_free, allclean_cancel_token_new,
        allclean_list_apps_cancellable,
    };
    let base = sandbox("apps-stop");
    let request = serde_json::json!({
        "home": base.join("home").to_string_lossy(),
        "appDirs": [base.join("Applications").to_string_lossy()],
    });
    #[cfg(target_os = "macos")]
    fake_app(
        &base.join("Applications"),
        "Sketchpad",
        "com.example.sketchpad",
    );
    let input = CString::new(request.to_string()).unwrap();
    let value: serde_json::Value = unsafe {
        let token = allclean_cancel_token_new();
        allclean_cancel_token_cancel(token);
        let out = allclean_list_apps_cancellable(input.as_ptr(), None, std::ptr::null_mut(), token);
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        allclean_cancel_token_free(token);
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(value["apps"].as_array().unwrap().len(), 0, "{value}");
    #[cfg(target_os = "macos")]
    assert_eq!(value["cancelled"], true, "{value}");
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn review_summary_through_ffi() {
    use allclean_engine::ffi::allclean_review_summary;
    let home = sandbox("review");
    write(&home.join("Downloads/backup.zip"), 2_000_000);
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "steps": ["largeFiles"],
        "largeFileMinBytes": 1_000_000,
    });
    let input = CString::new(request.to_string()).unwrap();
    let value: serde_json::Value = unsafe {
        let out = allclean_review_summary(input.as_ptr(), std::ptr::null());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(value["largeFiles"]["count"], 1, "{value}");
    assert!(value["duplicates"].is_null(), "{value}");
    assert_eq!(value["cancelled"], false, "{value}");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn review_findings_through_ffi() {
    use allclean_engine::ffi::allclean_review_findings;
    let home = sandbox("findings");
    write(&home.join("Downloads/backup.zip"), 2_000_000);
    let request = serde_json::json!({
        "home": home.to_string_lossy(),
        "steps": ["largeFiles"],
        "largeFileMinBytes": 1_000_000,
    });
    let input = CString::new(request.to_string()).unwrap();
    let value: serde_json::Value = unsafe {
        let out =
            allclean_review_findings(input.as_ptr(), None, std::ptr::null_mut(), std::ptr::null());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    };
    let items = value["largeFiles"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{value}");
    assert!(items[0]["path"].as_str().unwrap().ends_with("backup.zip"));
    assert!(value["duplicates"].is_null(), "{value}");
    assert_eq!(value["timedOut"], serde_json::json!([]), "{value}");
    assert_eq!(value["cancelled"], false, "{value}");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn an_empty_vendor_folder_goes_through_ffi() {
    use allclean_engine::ffi::allclean_remove_empty_app_folder;
    let base = sandbox("vendor-folder");
    let apps = base.join("Applications");
    let folder = apps.join("Adobe X");
    write(&folder.join(".DS_Store"), 10);
    let request = serde_json::json!({
        "path": folder.to_string_lossy(),
        "appDirs": [apps.to_string_lossy()],
    });
    let input = CString::new(request.to_string()).unwrap();
    let value: serde_json::Value = unsafe {
        let out = allclean_remove_empty_app_folder(input.as_ptr());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    };
    assert_eq!(value["removed"], true, "{value}");
    assert!(!folder.exists());
    assert!(apps.exists());
    let _ = fs::remove_dir_all(&base);
}
