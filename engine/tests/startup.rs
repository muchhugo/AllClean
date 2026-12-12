//! What starts with the computer, with a fake home folder and fake system folders.

use std::ffi::{CStr, CString, c_char};

use allclean_engine::ffi::{allclean_free_string, allclean_list_startup, allclean_set_startup};

fn call(f: unsafe extern "C" fn(*const c_char) -> *mut c_char, json: &str) -> serde_json::Value {
    let input = CString::new(json).unwrap();
    unsafe {
        let out = f(input.as_ptr());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_free_string(out);
        serde_json::from_str(&text).unwrap()
    }
}

#[test]
fn bad_json_is_an_error_not_a_crash() {
    assert!(call(allclean_list_startup, "{nope")["error"].is_string());
    assert!(call(allclean_set_startup, "nope")["error"].is_string());
}

#[cfg(all(unix, not(target_os = "macos")))]
mod linux {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;

    fn sandbox(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base =
            std::env::temp_dir().join(format!("allclean-startup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let system = base.join("etc/xdg/autostart");
        fs::create_dir_all(home.join(".config/autostart")).unwrap();
        fs::create_dir_all(&system).unwrap();
        (base, home, system)
    }

    fn entry(dir: &Path, file: &str, extra: &str) {
        let name = file.trim_end_matches(".desktop");
        fs::write(
            dir.join(file),
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec=/usr/bin/{name} --tray\n{extra}"),
        )
        .unwrap();
    }

    fn request(home: &Path, system: &Path, more: serde_json::Value) -> String {
        let mut value = serde_json::json!({
            "lang": "pt",
            "home": home.to_string_lossy(),
            "systemDirs": [system.to_string_lossy()],
        });
        value
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        value.to_string()
    }

    fn item<'a>(items: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
        items["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap_or_else(|| panic!("{id} in {items}"))
    }

    #[test]
    fn lists_autostart_entries_and_turns_them_off_and_on_with_an_override() {
        let (base, home, system) = sandbox("toggle");
        let user = home.join(".config/autostart");
        entry(&user, "notes.desktop", "");
        entry(&system, "updater.desktop", "");
        entry(
            &system,
            "applet.desktop",
            "X-GNOME-Autostart-enabled=false\n",
        );
        entry(&system, "mixer.desktop", "");
        entry(&user, "mixer.desktop", "Hidden=true\n");
        fs::write(system.join("README"), "not an entry").unwrap();

        let listed = call(
            allclean_list_startup,
            &request(&home, &system, serde_json::json!({})),
        );
        assert_eq!(listed["supported"], true);
        assert_eq!(listed["items"].as_array().unwrap().len(), 4);
        let notes = item(&listed, "autostart:notes.desktop");
        assert_eq!(notes["scope"], "user");
        assert_eq!(notes["kind"], "autostart");
        assert_eq!(notes["enabled"], true);
        assert_eq!(notes["program"], "/usr/bin/notes");
        assert_eq!(notes["canChange"], true);
        assert_eq!(notes["needsAdmin"], false);
        let mixer = item(&listed, "autostart:mixer.desktop");
        assert_eq!(mixer["scope"], "user", "the user's file wins");
        assert_eq!(mixer["enabled"], false);
        assert_eq!(item(&listed, "autostart:applet.desktop")["enabled"], false);
        assert_eq!(
            item(&listed, "autostart:updater.desktop")["scope"],
            "system"
        );

        // Turning a system entry off writes a user copy and leaves the system file alone.
        let original = fs::read_to_string(system.join("updater.desktop")).unwrap();
        let off = serde_json::json!({ "id": "autostart:updater.desktop", "enabled": false });
        let result = call(allclean_set_startup, &request(&home, &system, off));
        assert_eq!(result["changed"], true, "{result}");
        assert_eq!(result["item"]["enabled"], false);
        assert_eq!(result["item"]["scope"], "user");
        let copy = fs::read_to_string(user.join("updater.desktop")).unwrap();
        assert!(copy.contains("Hidden=true") && copy.contains("Exec=/usr/bin/updater --tray"));
        assert_eq!(
            fs::read_to_string(system.join("updater.desktop")).unwrap(),
            original
        );

        let on = serde_json::json!({ "id": "autostart:updater.desktop", "enabled": true });
        let result = call(allclean_set_startup, &request(&home, &system, on));
        assert_eq!(result["item"]["enabled"], true);
        assert!(
            fs::read_to_string(user.join("updater.desktop"))
                .unwrap()
                .contains("Hidden=false")
        );

        // A GNOME entry that was off comes back on with both keys set.
        let on = serde_json::json!({ "id": "autostart:applet.desktop", "enabled": true });
        let result = call(allclean_set_startup, &request(&home, &system, on));
        assert_eq!(result["item"]["enabled"], true, "{result}");

        // Already in that state: nothing to do.
        let same = serde_json::json!({ "id": "autostart:notes.desktop", "enabled": true });
        let result = call(allclean_set_startup, &request(&home, &system, same));
        assert_eq!(result["changed"], false);
        assert!(result["error"].is_null());

        // Ids not in the listing are refused.
        for id in ["autostart:../../.bashrc", "autostart:missing.desktop", "x"] {
            let bad = serde_json::json!({ "id": id, "enabled": false });
            let result = call(allclean_set_startup, &request(&home, &system, bad));
            assert_eq!(result["changed"], false);
            assert!(result["error"].is_string());
        }
        assert!(fs::read_dir(&user).unwrap().count() <= 4, "no stray files");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_linked_autostart_file_is_never_written_through() {
        let (base, home, system) = sandbox("link");
        let dotfiles = base.join("dotfiles");
        fs::create_dir_all(&dotfiles).unwrap();
        entry(&dotfiles, "sync.desktop", "");
        let user = home.join(".config/autostart");
        std::os::unix::fs::symlink(dotfiles.join("sync.desktop"), user.join("sync.desktop"))
            .unwrap();
        let before = fs::read_to_string(dotfiles.join("sync.desktop")).unwrap();

        let off = serde_json::json!({ "id": "autostart:sync.desktop", "enabled": false });
        let result = call(allclean_set_startup, &request(&home, &system, off));
        assert_eq!(result["changed"], false);
        assert!(result["error"].is_string(), "{result}");
        assert_eq!(
            fs::read_to_string(dotfiles.join("sync.desktop")).unwrap(),
            before
        );
        assert!(
            fs::symlink_metadata(user.join("sync.desktop"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let _ = fs::remove_dir_all(&base);
    }
}
