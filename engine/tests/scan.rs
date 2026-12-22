use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use allclean_engine::{Category, Lang, Rule, RuleKind, ScanRequest, TagKind, catalog, scan};

fn big_file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut f = File::create(path).unwrap();
    f.write_all(&vec![7u8; bytes]).unwrap();
}

fn age(path: &Path, days: u64) {
    let when = SystemTime::now() - Duration::from_secs(days * 86_400);
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        // Needed to open a folder on Windows.
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        fs::OpenOptions::new()
            .write(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)
            .unwrap()
    };
    #[cfg(not(windows))]
    let file = File::open(path).unwrap();
    file.set_modified(when).unwrap();
}

fn sandbox(name: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join(format!("allclean-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = root.join("home");
    let temp = root.join("tmp");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&temp).unwrap();
    (home, temp)
}

#[test]
fn finds_the_right_things_and_respects_rules() {
    let (home, temp) = sandbox("scan");
    let mb = 1_000_000;

    // A package cache: always offered, preselected.
    big_file(&home.join(".cargo/registry/cache/crate.tar"), 2 * mb);
    // Protected folders are never listed.
    big_file(&home.join("Documents/thesis.bin"), 5 * mb);
    // An old installer in Downloads, and a fresh one that should wait.
    let ext = catalog::installer_extensions()[0];
    let old = home.join(format!("Downloads/old-setup.{ext}"));
    big_file(&old, 2 * mb);
    age(&old, 30);
    big_file(&home.join(format!("Downloads/new-setup.{ext}")), 2 * mb);
    // An idle node_modules in a project folder.
    let nm = home.join("Projects/site/node_modules");
    big_file(&nm.join("pkg/index.js"), 2 * mb);
    age(&nm.join("pkg/index.js"), 100);
    age(&nm.join("pkg"), 100);
    age(&nm, 100);
    // A busy node_modules stays.
    big_file(
        &home.join("Projects/live/node_modules/pkg/index.js"),
        2 * mb,
    );
    // Temporary files untouched for days.
    let t = temp.join("leftover");
    big_file(&t.join("a.bin"), 2 * mb);
    age(&t.join("a.bin"), 5);
    age(&t, 5);
    // A small file is not worth listing.
    big_file(&temp.join("tiny"), 10);

    let req = ScanRequest {
        lang: Lang::En,
        rules: vec![
            Rule {
                kind: RuleKind::Path,
                value: "~/Documents".into(),
                note: String::new(),
            },
            Rule {
                kind: RuleKind::Pattern,
                value: "*.keep".into(),
                note: String::new(),
            },
        ],
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let mut seen = Vec::new();
    let result = scan(&req, &mut |p: &str| seen.push(p.to_string()));
    let find = |end: &str| {
        result
            .items
            .iter()
            .find(|i| i.path.replace('\\', "/").ends_with(end))
    };

    let cache = find("cache").expect("cargo cache");
    assert_eq!(cache.category, Category::Developer);
    assert_eq!(cache.tag_kind, TagKind::Cache);
    assert!(cache.safe_cache && cache.preselect);
    assert!(cache.size >= 2 * mb as u64);

    let inst = find(&format!("old-setup.{ext}")).expect("old installer");
    assert_eq!(inst.tag, "Old installer");
    assert!(inst.preselect);
    assert!(find(&format!("new-setup.{ext}")).is_none());

    let idle = find("site/node_modules").expect("idle node_modules");
    assert_eq!(idle.tag, "Unused for 3 months");
    assert!(idle.preselect);
    assert!(find("live/node_modules").is_none());

    // The temporary folder is one item: what is old enough inside it.
    let tmp = result
        .items
        .iter()
        .find(|i| Path::new(&i.path) == temp)
        .expect("temp folder");
    assert_eq!(tmp.category, Category::System);
    assert_eq!(tmp.tag, "Temporary");
    assert_eq!(tmp.name, "Temporary files");
    assert!(tmp.safe_cache && tmp.preselect);
    assert!(tmp.size >= 2 * mb as u64);
    assert!(find("leftover").is_none(), "listed inside the temp item");

    assert!(find("thesis.bin").is_none() && find("Documents").is_none());
    assert!(find("tiny").is_none());
    assert!(!seen.is_empty(), "progress was reported");
    // Biggest first.
    assert!(result.items.windows(2).all(|w| w[0].size >= w[1].size));

    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

#[test]
fn json_round_trip_through_c() {
    use std::ffi::{CStr, CString};
    let (home, temp) = sandbox("ffi");
    big_file(&home.join(".cargo/registry/cache/x.tar"), 2_000_000);
    let req = serde_json::json!({
        "lang": "pt",
        "skipRecentDays": 7,
        "home": home.to_string_lossy(),
        "tempDir": temp.to_string_lossy(),
        "rules": [{"kind": "path", "value": "~/Documents", "id": "ignored", "isDefault": true}],
        "running": {"bundleIds": ["com.example.app"], "names": ["Example"]}
    })
    .to_string();
    let c = CString::new(req).unwrap();
    unsafe {
        let out = allclean_engine::ffi::allclean_scan(c.as_ptr(), None, std::ptr::null_mut());
        let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
        allclean_engine::ffi::allclean_free_string(out);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let items = v["items"].as_array().expect(&text);
        let cache = items
            .iter()
            .find(|i| i["path"].as_str().unwrap().ends_with("cache"))
            .unwrap();
        assert_eq!(cache["name"], "Cache do Cargo");
        assert_eq!(cache["tagKind"], "cache");
        assert_eq!(cache["category"], "developer");
        assert!(cache["gitRepo"].is_null());

        let bad = CString::new("not json").unwrap();
        let out = allclean_engine::ffi::allclean_scan(bad.as_ptr(), None, std::ptr::null_mut());
        assert!(CStr::from_ptr(out).to_str().unwrap().contains("error"));
        allclean_engine::ffi::allclean_free_string(out);

        let lang = CString::new("pt-BR").unwrap();
        let out = allclean_engine::ffi::allclean_defaults(lang.as_ptr());
        let d: serde_json::Value =
            serde_json::from_str(CStr::from_ptr(out).to_str().unwrap()).unwrap();
        allclean_engine::ffi::allclean_free_string(out);
        assert!(
            d["rules"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["note"] == "Chaves SSH")
        );
        assert!(!d["devRoots"].as_array().unwrap().is_empty());
    }
    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

#[test]
fn speaks_spanish() {
    assert_eq!(Lang::from_tag("es-MX"), Lang::Es);

    let (home, temp) = sandbox("es");
    let mb = 1_000_000;
    big_file(&home.join(".cargo/registry/cache/crate.tar"), 2 * mb);
    let ext = catalog::installer_extensions()[0];
    let old = home.join(format!("Downloads/old-setup.{ext}"));
    big_file(&old, 2 * mb);
    age(&old, 30);

    let req = ScanRequest {
        lang: Lang::Es,
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let mut steps = Vec::new();
    let result = scan(&req, &mut |p: &str| steps.push(p.to_string()));
    let find = |end: &str| {
        result
            .items
            .iter()
            .find(|i| i.path.replace('\\', "/").ends_with(end))
    };

    let cache = find("registry/cache").expect("cargo cache");
    assert_eq!(cache.name, "Caché de Cargo");
    assert_eq!(cache.tag, "Caché");
    let inst = find(&format!("old-setup.{ext}")).expect("old installer");
    assert_eq!(inst.tag, "Instalador antiguo");
    assert!(steps.iter().any(|s| s == "Cachés y carpetas conocidas"));
    assert!(
        catalog::default_rules(Lang::Es)
            .iter()
            .any(|r| r.note == "Claves SSH")
    );

    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

#[test]
fn dedupe_keeps_the_outer_folder() {
    use allclean_engine::Item;
    let item = |p: &str, size| Item {
        path: p.into(),
        name: p.into(),
        category: Category::System,
        size,
        modified: None,
        age_days: 0,
        tag: String::new(),
        tag_kind: TagKind::Info,
        safe_cache: false,
        preselect: false,
        git_repo: None,
        app_icon: None,
        read_only: false,
        note: None,
    };
    let kept = allclean_engine::scanner::dedupe(vec![
        item("/a/b/c", 1),
        item("/a/b", 2),
        item("/a/bc", 3),
    ]);
    let paths: Vec<&str> = kept.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(paths, ["/a/b", "/a/bc"]);
}

#[test]
fn a_cancelled_scan_stops_and_returns_nothing() {
    use std::sync::atomic::AtomicBool;

    let (home, temp) = sandbox("cancel");
    big_file(&home.join(".cargo/registry/cache/crate.tar"), 2_000_000);
    let request = ScanRequest {
        home: Some(home.to_string_lossy().into_owned()),
        temp_dir: Some(temp.to_string_lossy().into_owned()),
        ..ScanRequest::default()
    };

    let stopped = AtomicBool::new(true);
    let mut messages = Vec::new();
    let result =
        allclean_engine::scan_cancellable(&request, &mut |m| messages.push(m.to_owned()), &stopped);
    assert!(result.cancelled);
    assert!(result.items.is_empty());

    let running = AtomicBool::new(false);
    let mut steps = Vec::new();
    let result =
        allclean_engine::scan_cancellable(&request, &mut |m| steps.push(m.to_owned()), &running);
    assert!(!result.cancelled);
    assert!(!result.items.is_empty());
    // Each step is named, so the screen never sits on "Starting…".
    assert!(steps.iter().any(|s| s == "Known caches and folders"));
}

#[cfg(not(target_os = "macos"))]
#[test]
fn finds_firefox_profile_and_flatpak_caches() {
    let (home, temp) = sandbox("profiles");
    big_file(
        &home.join("AppData/Local/Mozilla/Firefox/Profiles/ab12.default/cache2/entries/x"),
        2_000_000,
    );
    big_file(&home.join(".var/app/org.gimp.GIMP/cache/x"), 2_000_000);
    big_file(&home.join(".var/app/org.gimp.GIMP/data/keep"), 2_000_000);
    let req = ScanRequest {
        lang: Lang::En,
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let result = scan(&req, &mut |_: &str| {});
    let paths: Vec<String> = result
        .items
        .iter()
        .map(|i| i.path.replace('\\', "/"))
        .collect();
    assert!(
        paths.iter().any(|p| p.ends_with("ab12.default/cache2")),
        "{paths:?}"
    );
    assert!(
        paths.iter().any(|p| p.ends_with("org.gimp.GIMP/cache")),
        "{paths:?}"
    );
    assert!(!paths.iter().any(|p| p.contains("/data")), "{paths:?}");
    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn finds_app_and_container_caches_but_not_their_data() {
    let (home, temp) = sandbox("app-caches");
    // Both apps are installed, so their folders aren't offered whole as leftovers.
    let apps = home.join("Applications");
    fs::create_dir_all(apps.join("Slack.app")).unwrap();
    let notes = apps.join("Notes Example.app/Contents");
    fs::create_dir_all(&notes).unwrap();
    fs::write(
        notes.join("Info.plist"),
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.example.Notes</string></dict></plist>"#,
    )
    .unwrap();
    let support = home.join("Library/Application Support");
    big_file(&support.join("Slack/Cache/Cache_Data/a"), 2_000_000);
    big_file(
        &support.join("Slack/Service Worker/CacheStorage/b"),
        2_000_000,
    );
    big_file(&support.join("Slack/storage/keep"), 2_000_000);
    // Something Apple keeps is never offered.
    big_file(&support.join("com.apple.TV/Cache/c"), 2_000_000);
    // A running app's caches wait.
    big_file(&support.join("Discord/Cache/d"), 2_000_000);
    // Containers are read only with Full Disk Access, which this folder stands for.
    fs::create_dir_all(home.join("Library/Safari")).unwrap();
    let containers = home.join("Library/Containers");
    big_file(
        &containers.join("com.example.Notes/Data/Library/Caches/e"),
        2_000_000,
    );
    big_file(
        &containers.join("com.example.Notes/Data/Documents/keep"),
        2_000_000,
    );
    big_file(
        &containers.join("com.apple.mail/Data/Library/Mail Downloads/f.pdf"),
        2_000_000,
    );
    // Attachments are not a cache, so only old ones are offered.
    let mail_downloads = containers.join("com.apple.mail/Data/Library/Mail Downloads");
    age(&mail_downloads.join("f.pdf"), 30);
    age(&mail_downloads, 30);
    let req = ScanRequest {
        lang: Lang::En,
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        running: allclean_engine::RunningApps {
            bundle_ids: vec![],
            names: vec!["Discord".into()],
        },
        ..ScanRequest::default()
    };
    let result = scan(&req, &mut |_: &str| {});
    let find = |end: &str| result.items.iter().find(|i| i.path.ends_with(end));

    let slack = find("Slack/Cache").expect("Slack cache");
    assert!(slack.safe_cache && slack.preselect);
    // Each one carries the app it belongs to, for its icon.
    assert!(
        slack
            .app_icon
            .as_deref()
            .is_some_and(|p| p.ends_with("Slack.app")),
        "{:?}",
        slack.app_icon
    );
    assert!(find("Service Worker/CacheStorage").is_some());
    assert!(!result.items.iter().any(|i| i.path.contains("storage")));
    assert!(find("com.apple.TV/Cache").is_none());
    assert!(find("Discord/Cache").is_none());
    let notes = find("com.example.Notes/Data/Library/Caches").expect("container cache");
    assert!(notes.safe_cache);
    assert!(
        notes
            .app_icon
            .as_deref()
            .is_some_and(|p| p.ends_with("Notes Example.app"))
    );
    assert!(!result.items.iter().any(|i| i.path.contains("Documents")));
    let mail = find("Mail Downloads").expect("Mail attachments");
    assert!(!mail.preselect && !mail.safe_cache);
    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn flatpak_cache_carries_its_launcher_icon() {
    let base = std::env::temp_dir().join(format!("allclean-icon-{}", std::process::id()));
    let home = base.join("home");
    let temp = base.join("tmp");
    fs::create_dir_all(&temp).unwrap();
    big_file(&home.join(".var/app/com.example.Paint/cache/c"), 2_000_000);
    let launchers = home.join(".local/share/applications");
    fs::create_dir_all(&launchers).unwrap();
    fs::write(
        launchers.join("com.example.Paint.desktop"),
        "[Desktop Entry]\nName=Paint\nIcon=com.example.Paint\nExec=paint %U\n",
    )
    .unwrap();
    let icon = home.join(".local/share/icons/hicolor/128x128/apps/com.example.Paint.png");
    fs::create_dir_all(icon.parent().unwrap()).unwrap();
    fs::write(&icon, b"png").unwrap();
    // A launcher whose icon points outside the icon folders gives nothing.
    fs::write(
        launchers.join("evil.desktop"),
        "[Desktop Entry]\nName=Evil\nIcon=../../../../etc/passwd\n",
    )
    .unwrap();

    let req = ScanRequest {
        lang: Lang::En,
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let result = scan(&req, &mut |_: &str| {});
    let paint = result
        .items
        .iter()
        .find(|i| i.path.ends_with("com.example.Paint/cache"))
        .expect("flatpak cache");
    assert_eq!(
        paint.app_icon.as_deref(),
        Some(icon.to_string_lossy().as_ref())
    );
    fs::remove_dir_all(&base).unwrap();
}

/// Linux: every folder in ~/.cache is a cache by the XDG rules, except one a running
/// program talks through. Places worth a look come with a note and are never ticked.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn linux_caches_and_places_worth_a_look() {
    let (home, temp) = sandbox("xdg");
    let mb = 1_000_000;
    big_file(&home.join(".cache/some-tool/blob.bin"), 2 * mb);
    big_file(&home.join(".cache/agent/blob.bin"), 2 * mb);
    let _socket = std::os::unix::net::UnixListener::bind(home.join(".cache/agent/sock"));
    big_file(
        &home.join(".local/share/Steam/steamapps/shadercache/123/a.bin"),
        2 * mb,
    );
    let profile = home.join(".config/google-chrome/Profile 1");
    big_file(&profile.join("Preferences"), 10);
    big_file(&profile.join("GPUCache/data_1"), 2 * mb);
    big_file(&profile.join("History"), 2 * mb);
    big_file(&home.join(".config/discord/Code Cache/js/x"), 2 * mb);
    // Seen as open, so both count as installed; open apps are checked elsewhere.
    let req = ScanRequest {
        lang: Lang::Pt,
        skip_running_apps: false,
        running: allclean_engine::RunningApps {
            bundle_ids: Vec::new(),
            names: vec!["google-chrome".into(), "discord".into()],
        },
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let result = scan(&req, &mut |_| {});
    let find = |end: &str| result.items.iter().find(|i| i.path.ends_with(end));

    let tool = find(".cache/some-tool").expect("cache folder");
    assert!(tool.safe_cache && tool.preselect);
    assert_eq!(tool.name, "Cache: some-tool");
    assert!(
        find(".cache/agent").is_none(),
        "in use by a running program"
    );

    let shaders = find("steamapps/shadercache").expect("steam shaders");
    assert!(!shaders.safe_cache && !shaders.preselect);
    assert!(shaders.note.as_deref().is_some_and(|n| n.contains("jogos")));

    // Every Chromium profile, not only the first, and Electron apps' own caches.
    let gpu = find("Profile 1/GPUCache").expect("second profile's GPU cache");
    assert_eq!(gpu.name, "Google Chrome (Profile 1): cache");
    assert!(gpu.safe_cache);
    assert!(find("Profile 1/History").is_none() && find("Profile 1").is_none());
    assert!(find("discord/Code Cache").is_some_and(|i| i.safe_cache));

    // Shared places of the real system are left out when scanning another home folder.
    assert!(find("/var/tmp").is_none());
    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

/// Linux lets a file name hold bytes that aren't text. Such a path can't be named back to the
/// engine, so it is left out instead of listed under a name that reads as already gone.
#[cfg(target_os = "linux")]
#[test]
fn names_that_are_not_text_are_left_out() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let (home, temp) = sandbox("not-utf8");
    let ext = catalog::installer_extensions()[0];
    let name = [b"setup-\xff.".as_slice(), ext.as_bytes()].concat();
    let odd = home.join("Downloads").join(OsStr::from_bytes(&name));
    let plain = home.join(format!("Downloads/setup.{ext}"));
    for path in [&odd, &plain] {
        big_file(path, 2_000_000);
        age(path, 30);
    }
    let req = ScanRequest {
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let result = scan(&req, &mut |_: &str| {});
    let paths: Vec<&str> = result.items.iter().map(|i| i.path.as_str()).collect();
    assert!(paths.iter().any(|p| Path::new(p) == plain), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains('\u{FFFD}')), "{paths:?}");
    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}

/// A log written to again after the scan stays in the temporary folder, so it is not freed.
#[test]
fn what_stays_in_the_temporary_folder_is_not_counted_as_freed() {
    use allclean_engine::{TrashRequest, TrashTarget, move_to_trash};
    let (home, temp) = sandbox("swept-freed");
    let mb = 1_000_000;
    for name in ["old.bin", "app.log"] {
        big_file(&temp.join(name), 2 * mb);
        age(&temp.join(name), 5);
    }
    let req = ScanRequest {
        home: Some(home.to_string_lossy().into()),
        temp_dir: Some(temp.to_string_lossy().into()),
        ..ScanRequest::default()
    };
    let result = scan(&req, &mut |_: &str| {});
    let item = result
        .items
        .iter()
        .find(|i| Path::new(&i.path) == temp)
        .expect("temp folder");
    assert!(item.size >= 4 * mb as u64);

    // The app writes to its log again before the clean.
    fs::OpenOptions::new()
        .append(true)
        .open(temp.join("app.log"))
        .unwrap()
        .write_all(b"more")
        .unwrap();
    let res = move_to_trash(&TrashRequest {
        items: vec![TrashTarget {
            path: item.path.clone(),
            git_repo: None,
        }],
        permanent: true,
        home: req.home.clone(),
        temp_dir: req.temp_dir.clone(),
        ..TrashRequest::default()
    });
    assert!(temp.join("app.log").exists() && !temp.join("old.bin").exists());
    let freed = res.freed_bytes(&[(item.path.clone(), item.size)]);
    assert!(
        (2 * mb as u64..3 * mb as u64).contains(&freed),
        "freed {freed}, only old.bin went"
    );
    fs::remove_dir_all(home.parent().unwrap()).unwrap();
}
