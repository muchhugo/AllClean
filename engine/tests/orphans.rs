//! Leftovers of removed apps on Windows and Linux, with fake home folders.

use std::fs;
use std::path::{Path, PathBuf};

use allclean_engine::apps::InstalledApps;
use allclean_engine::orphans::{
    KnownApps, Place, linux_known_apps, linux_leftovers, windows_leftovers,
};

fn sandbox(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("allclean-orph-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn big_file(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![3u8; bytes]).unwrap();
}

/// Sets the date of a folder and everything inside it `days` back.
#[cfg(all(unix, not(target_os = "macos")))]
fn age_all(path: &Path, days: u64) {
    use std::fs::File;
    use std::time::{Duration, SystemTime};
    let when = SystemTime::now() - Duration::from_secs(days * 86_400);
    for entry in walkdir_list(path) {
        File::open(&entry).unwrap().set_modified(when).unwrap();
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn walkdir_list(path: &Path) -> Vec<PathBuf> {
    let mut list = vec![path.to_path_buf()];
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            list.extend(walkdir_list(&entry.unwrap().path()));
        }
    }
    list
}

fn known(names: &[&str]) -> KnownApps {
    let mut k = KnownApps::default();
    for n in names {
        k.add(n);
    }
    k
}

const INSTALLED: &[&str] = &[
    "Google Chrome",
    "Mozilla Firefox",
    "Spotify",
    "Discord Inc.",
    "Visual Studio Code",
    "7-Zip",
    "VLC media player",
    "VideoLAN",
    "Steam",
    "Valve Corporation",
    "OBS Studio",
];

#[test]
fn windows_offers_only_folders_of_programs_that_are_gone() {
    let home = sandbox("win");
    let local = home.join("AppData/Local");
    let roaming = home.join("AppData/Roaming");
    let program_data = home.join("ProgramData");
    for dir in [
        local.join("OldEditor"),
        local.join("Spotify"),
        local.join("Microsoft"),
        local.join("NVIDIA"),
        local.join("Temp"),
        local.join("Packages"),
        roaming.join("discord"),
        roaming.join("RetroGameLauncher"),
        roaming.join("obs-studio"),
        program_data.join("GoneVendor"),
        program_data.join("Microsoft"),
        program_data.join("VideoLAN"),
    ] {
        fs::create_dir_all(dir).unwrap();
    }
    big_file(&local.join("stray-file.dat"), 10);

    let found = windows_leftovers(&home, Some(&program_data), &known(INSTALLED));
    let names: Vec<(&str, Place)> = found.iter().map(|l| (l.app.as_str(), l.place)).collect();
    assert_eq!(
        names,
        [
            ("OldEditor", Place::WindowsLocal),
            ("RetroGameLauncher", Place::WindowsRoaming),
            ("GoneVendor", Place::WindowsProgramData),
        ]
    );
    assert!(found[2].place.is_read_only());
    assert!(!found[0].place.is_read_only());

    // Without ProgramData, and with no installed list at all, nothing extra is offered.
    assert_eq!(windows_leftovers(&home, None, &known(INSTALLED)).len(), 2);
    assert!(windows_leftovers(&home, None, &KnownApps::default()).is_empty());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn linux_matches_launchers_flatpaks_snaps_and_programs() {
    let base = sandbox("linux-known");
    let home = base.join("home");
    let root = base.join("root");
    fs::create_dir_all(root.join("usr/share/applications")).unwrap();
    fs::write(
        root.join("usr/share/applications/org.gnome.Maps.desktop"),
        "[Desktop Entry]\nName=Maps\nExec=gnome-maps\n",
    )
    .unwrap();
    fs::write(
        root.join("usr/share/applications/code.desktop"),
        "[Desktop Entry]\nName=Visual Studio Code\nExec=/usr/share/code/code %F\nStartupWMClass=Code\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("var/lib/flatpak/app/com.spotify.Client")).unwrap();
    fs::create_dir_all(root.join("snap/telegram-desktop")).unwrap();
    fs::create_dir_all(root.join("usr/share/libreoffice")).unwrap();
    fs::create_dir_all(root.join("opt/zoom")).unwrap();
    for program in ["htop", "nvim", "git", "obs", "vlc", "steam"] {
        big_file(&root.join("usr/bin").join(program), 1);
    }
    for dir in [
        ".config/Code",
        ".config/libreoffice",
        ".config/htop",
        ".config/dconf",
        ".config/gtk-3.0",
        ".config/autostart",
        ".config/OldPaintTool",
        ".cache/spotify",
        ".cache/zoom",
        ".cache/fontconfig",
        ".cache/abandoned-game",
        ".local/share/telegram-desktop",
        ".local/share/keyrings",
        ".local/share/Trash",
        ".local/share/gnome-maps",
        ".local/share/ForgottenNotes",
    ] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }

    let known = linux_known_apps(&home, &root, &InstalledApps::default());
    let found = linux_leftovers(&home, &known);
    let names: Vec<(&str, Place)> = found.iter().map(|l| (l.app.as_str(), l.place)).collect();
    assert_eq!(
        names,
        [
            ("OldPaintTool", Place::LinuxConfig),
            ("abandoned-game", Place::LinuxCache),
            ("ForgottenNotes", Place::LinuxData),
        ]
    );
    let _ = fs::remove_dir_all(&base);
}

#[cfg(unix)]
#[test]
fn linux_keeps_data_of_apps_in_opt_appimages_user_tools_and_logins() {
    let base = sandbox("linux-more");
    let home = base.join("home");
    let root = base.join("root");
    let launchers = root.join("usr/share/applications");
    fs::create_dir_all(&launchers).unwrap();
    // Brave starts through a link in /usr/bin and keeps its data in "BraveSoftware".
    fs::write(
        launchers.join("brave-browser.desktop"),
        "[Desktop Entry]\nName=Brave Web Browser\nExec=/usr/bin/brave-browser-stable %U\n",
    )
    .unwrap();
    // Unity Hub keeps its data in "unity3d".
    fs::write(
        launchers.join("unityhub.desktop"),
        "[Desktop Entry]\nName=Unity Hub\nExec=/opt/unityhub/unityhub %U\n",
    )
    .unwrap();
    // A program in its maker's folder in /opt, started through a link with a short name.
    fs::write(
        launchers.join("pf.desktop"),
        "[Desktop Entry]\nName=PF\nExec=env GDK_SCALE=2 /usr/bin/pf %F\n",
    )
    .unwrap();
    big_file(&root.join("opt/acme/pixelforge/pf"), 1);
    for program in [
        "htop", "nvim", "git", "obs", "vlc", "steam", "curl", "wget", "less",
    ] {
        big_file(&root.join("usr/bin").join(program), 1);
    }
    big_file(&home.join("Applications/LM-Studio-0.3.5-x64.AppImage"), 1);
    big_file(&home.join("Downloads/Obsidian-1.5.3.AppImage"), 1);
    big_file(&home.join("go/bin/lazygit"), 1);
    big_file(&home.join(".bun/bin/opencode"), 1);
    big_file(&root.join("home/linuxbrew/.linuxbrew/bin/btop"), 1);
    for dir in [
        ".config/BraveSoftware",
        ".cache/BraveSoftware",
        ".config/unity3d",
        ".config/pixelforge",
        ".config/LM Studio",
        ".config/obsidian",
        ".config/lazygit",
        ".local/share/opencode",
        ".config/btop",
        ".config/gcloud",
        ".config/github-copilot",
        ".config/gh",
        ".config/rclone",
        ".local/share/webkitgtk",
        ".cache/webkitgtk-6.0",
        ".config/OldPaintTool",
    ] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }

    let known = linux_known_apps(&home, &root, &InstalledApps::default());
    let found = linux_leftovers(&home, &known);
    let names: Vec<&str> = found.iter().map(|l| l.app.as_str()).collect();
    assert_eq!(names, ["OldPaintTool"]);
    let _ = fs::remove_dir_all(&base);
}

#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn the_scan_lists_old_leftovers_and_leaves_recent_or_protected_ones() {
    use allclean_engine::{Category, Lang, Rule, RuleKind, ScanRequest, TagKind, scan};

    let base = sandbox("scan");
    let home = base.join("home");
    let temp = base.join("tmp");
    fs::create_dir_all(&temp).unwrap();
    let mb = 1_000_000;
    let old_config = home.join(".config/qzxjvw-1");
    big_file(&old_config.join("settings.db"), 2 * mb);
    age_all(&old_config, 60);
    let old_cache = home.join(".cache/qzxjvw-2");
    big_file(&old_cache.join("shaders.bin"), 2 * mb);
    age_all(&old_cache, 60);
    let fresh = home.join(".local/share/qzxjvw-3");
    big_file(&fresh.join("data.bin"), 2 * mb);
    let protected = home.join(".config/qzxjvw-4");
    big_file(&protected.join("data.bin"), 2 * mb);
    age_all(&protected, 60);

    let request = ScanRequest {
        lang: Lang::Pt,
        home: Some(home.to_string_lossy().into_owned()),
        temp_dir: Some(temp.to_string_lossy().into_owned()),
        rules: vec![Rule {
            kind: RuleKind::Path,
            value: "~/.config/qzxjvw-4".into(),
            note: String::new(),
        }],
        ..ScanRequest::default()
    };
    let result = scan(&request, &mut |_: &str| {});
    let orphans: Vec<_> = result
        .items
        .iter()
        .filter(|i| i.category == Category::Orphans)
        .collect();
    let find = |end: &str| orphans.iter().find(|i| i.path.ends_with(end));

    let config = find("qzxjvw-1").expect("old settings folder");
    assert_eq!(config.name, "Restos de qzxjvw-1 (configurações)");
    assert_eq!(config.tag_kind, TagKind::Gone);
    assert!(!config.preselect, "data is never preselected");
    assert!(!config.read_only);
    let cache = find("qzxjvw-2").expect("old cache folder");
    assert!(cache.preselect, "an old cache of a removed app is");
    assert!(find("qzxjvw-3").is_none(), "changed recently");
    assert!(find("qzxjvw-4").is_none(), "never delete list");
    let _ = fs::remove_dir_all(&base);
}
