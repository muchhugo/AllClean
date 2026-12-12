//! Listing and emptying Trash folders, with fake home folders and fake volumes.
#![cfg(unix)]

use std::ffi::{CStr, CString, c_char};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use allclean_engine::ffi::{allclean_empty_trashes, allclean_free_string, allclean_list_trashes};

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("allclean-trashes-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![5u8; bytes]).unwrap();
}

fn call(f: unsafe extern "C" fn(*const c_char) -> *mut c_char, json: &str) -> serde_json::Value {
    let input = CString::new(json).unwrap();
    unsafe {
        let out = f(input.as_ptr());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    }
}

fn my_uid(base: &Path) -> u32 {
    fs::metadata(base).unwrap().uid()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(not(target_os = "macos"))]
#[test]
fn lists_and_empties_freedesktop_trashes_without_following_links() {
    let base = sandbox("xdg");
    let uid = my_uid(&base);
    let home = base.join("home");
    let trash = home.join(".local/share/Trash");
    write(&trash.join("files/photo.jpg"), 40_000);
    write(&trash.join("files/folder/inner.txt"), 20_000);
    write(&trash.join("info/photo.jpg.trashinfo"), 60);
    write(&trash.join("info/folder.trashinfo"), 60);
    write(&trash.join("directorysizes"), 30);
    let precious = base.join("precious");
    write(&precious.join("keep.txt"), 100);
    std::os::unix::fs::symlink(&precious, trash.join("files/link-to-precious")).unwrap();

    let pen = base.join("media/PEN");
    let own = pen.join(format!(".Trash-{uid}"));
    write(&own.join("files/video.mp4"), 80_000);
    let shared_root = pen.join(".Trash");
    let shared = shared_root.join(uid.to_string());
    write(&shared.join("files/old.iso"), 10_000);
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&shared_root, fs::Permissions::from_mode(0o1777)).unwrap();
    }
    // Without the sticky bit a shared .Trash is not trusted.
    let other = base.join("media/OTHER");
    write(&other.join(format!(".Trash/{uid}/files/x")), 10_000);

    let volumes = [text(&pen), text(&other)];
    let request = serde_json::json!({ "lang": "pt", "home": text(&home), "volumes": volumes });
    let listed = call(allclean_list_trashes, &request.to_string());
    let trashes = listed["trashes"].as_array().expect("trashes");
    let ids: Vec<&str> = trashes.iter().map(|t| t["id"].as_str().unwrap()).collect();
    assert_eq!(ids, [text(&trash), text(&shared), text(&own)]);
    assert_eq!(trashes[0]["name"], "Lixeira");
    assert_eq!(trashes[0]["kind"], "home");
    assert_eq!(trashes[0]["items"], 3);
    assert!(trashes[0]["size"].as_u64().unwrap() >= 60_000);
    assert_eq!(trashes[2]["name"], "Lixeira de PEN");
    assert_eq!(trashes[2]["kind"], "volume");
    assert_eq!(trashes[2]["volume"], text(&pen));
    assert_eq!(listed["needsFullDiskAccess"], false);

    let empty = serde_json::json!({
        "home": text(&home),
        "volumes": volumes,
        "ids": [text(&trash), text(&own), text(&precious), "/"],
    });
    let result = call(allclean_empty_trashes, &empty.to_string());
    assert_eq!(
        result["emptied"],
        serde_json::json!([text(&trash), text(&own)])
    );
    assert_eq!(result["refused"], serde_json::json!([text(&precious), "/"]));
    assert!(result["failed"].as_array().unwrap().is_empty());
    assert!(result["freedBytes"].as_u64().unwrap() >= 140_000);

    // The folders stay, their contents are gone, and nothing outside was touched.
    assert!(trash.join("files").is_dir() && trash.join("info").is_dir());
    assert_eq!(fs::read_dir(trash.join("files")).unwrap().count(), 0);
    assert_eq!(fs::read_dir(trash.join("info")).unwrap().count(), 0);
    assert!(!trash.join("directorysizes").exists());
    assert!(precious.join("keep.txt").exists());
    assert!(own.join("files").is_dir());
    assert!(shared.join("files/old.iso").exists(), "not chosen");
    let _ = fs::remove_dir_all(&base);
}

#[cfg(target_os = "macos")]
#[test]
fn lists_and_empties_mac_trashes() {
    let base = sandbox("mac");
    let uid = my_uid(&base);
    let home = base.join("home");
    let trash = home.join(".Trash");
    write(&trash.join("photo.jpg"), 40_000);
    write(&trash.join(".DS_Store"), 10);
    let volume = base.join("Volumes/PEN");
    let on_volume = volume.join(format!(".Trashes/{uid}"));
    write(&on_volume.join("video.mp4"), 80_000);

    let volumes = [text(&volume)];
    let request = serde_json::json!({ "lang": "en", "home": text(&home), "volumes": volumes });
    let listed = call(allclean_list_trashes, &request.to_string());
    let trashes = listed["trashes"].as_array().expect("trashes");
    assert_eq!(trashes.len(), 2);
    assert_eq!(trashes[0]["items"], 1);
    assert_eq!(trashes[1]["name"], "Trash on PEN");

    let empty =
        serde_json::json!({ "home": text(&home), "volumes": volumes, "ids": [text(&trash)] });
    let result = call(allclean_empty_trashes, &empty.to_string());
    assert_eq!(result["emptied"], serde_json::json!([text(&trash)]));
    assert!(trash.is_dir());
    assert_eq!(fs::read_dir(&trash).unwrap().count(), 0);
    assert!(on_volume.join("video.mp4").exists());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn bad_json_is_an_error_not_a_crash() {
    let value = call(allclean_list_trashes, "{nope");
    assert!(value["error"].is_string());
    let value = call(allclean_empty_trashes, "nope");
    assert!(value["error"].is_string());
}
