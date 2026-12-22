//! The optional privacy cleanup, end to end: what the scan lists and what a cleanup removes.

use std::fs;
use std::path::{Path, PathBuf};

use allclean_engine::{
    Category, FailReason, PrivacyKind, RunningApps, ScanRequest, TrashRequest, TrashResult,
    TrashTarget, move_to_trash, scan,
};

/// Chrome's folder on this system, from the home folder.
fn chrome_root() -> &'static str {
    if cfg!(target_os = "macos") {
        "Library/Application Support/Google/Chrome"
    } else if cfg!(windows) {
        "AppData/Local/Google/Chrome/User Data"
    } else {
        ".config/google-chrome"
    }
}

/// The names Chrome runs under, as each interface reports them.
fn chrome_open() -> RunningApps {
    RunningApps {
        bundle_ids: vec!["com.google.Chrome".into()],
        names: vec!["Google Chrome".into(), "chrome".into()],
    }
}

fn file(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"data").unwrap();
}

/// A home folder with one Chrome profile, its history, cookies, saved passwords and bookmarks.
struct Sandbox {
    base: PathBuf,
    home: PathBuf,
    profile: PathBuf,
}

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let base =
            std::env::temp_dir().join(format!("allclean-privacy-it-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let profile = home.join(chrome_root()).join("Default");
        for name in [
            "Preferences",
            "History",
            "History-journal",
            "Network/Cookies",
            "Login Data",
            "Bookmarks",
        ] {
            file(&profile.join(name));
        }
        fs::create_dir_all(base.join("tmp")).unwrap();
        Sandbox {
            base,
            home,
            profile,
        }
    }

    fn scan(&self, privacy: bool, running: RunningApps) -> Vec<allclean_engine::Item> {
        let request = ScanRequest {
            home: Some(self.home.to_string_lossy().into_owned()),
            temp_dir: Some(self.base.join("tmp").to_string_lossy().into_owned()),
            privacy,
            running,
            ..ScanRequest::default()
        };
        scan(&request, &mut |_| {}).items
    }

    /// What went, from [`Sandbox::cleanup`].
    fn clean(&self, paths: &[PathBuf], privacy: bool, running: RunningApps) -> Vec<String> {
        self.cleanup(paths, privacy, running).done
    }

    /// Deletes for good, so no test touches the real Trash.
    fn cleanup(&self, paths: &[PathBuf], privacy: bool, running: RunningApps) -> TrashResult {
        let request = TrashRequest {
            items: paths
                .iter()
                .map(|p| TrashTarget {
                    path: p.to_string_lossy().into_owned(),
                    privacy,
                    ..TrashTarget::default()
                })
                .collect(),
            permanent: true,
            home: Some(self.home.to_string_lossy().into_owned()),
            temp_dir: Some(self.base.join("tmp").to_string_lossy().into_owned()),
            running,
            ..TrashRequest::default()
        };
        move_to_trash(&request)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

#[test]
fn the_category_is_absent_unless_turned_on() {
    let s = Sandbox::new("off");
    let off = s.scan(false, RunningApps::default());
    assert!(
        off.iter().all(|i| i.category != Category::Privacy),
        "{off:?}"
    );

    let on = s.scan(true, RunningApps::default());
    let privacy: Vec<_> = on
        .iter()
        .filter(|i| i.category == Category::Privacy)
        .collect();
    let history = privacy
        .iter()
        .find(|i| Path::new(&i.path) == s.profile.join("History"))
        .expect("history listed");
    assert_eq!(history.privacy.as_ref().unwrap().kind, PrivacyKind::History);
    let cookies = privacy
        .iter()
        .find(|i| Path::new(&i.path) == s.profile.join("Network/Cookies"))
        .expect("cookies listed");
    assert!(
        cookies
            .privacy
            .as_ref()
            .unwrap()
            .loss
            .contains("Google Chrome"),
        "the question names the browser"
    );
    // Small as they are, they are listed, and never ticked or part of the quick clean.
    assert!(
        privacy
            .iter()
            .all(|i| !i.preselect && !i.safe_cache && !i.read_only)
    );
    assert!(
        !privacy
            .iter()
            .any(|i| i.path.contains("Login Data") || i.path.contains("Bookmarks"))
    );
}

#[test]
fn an_open_browser_is_only_shown() {
    let s = Sandbox::new("open");
    let items = s.scan(true, chrome_open());
    let history = items
        .iter()
        .find(|i| Path::new(&i.path) == s.profile.join("History"))
        .expect("history listed");
    assert!(history.read_only && !history.preselect);
    assert!(history.note.as_deref().unwrap_or("").contains("Close"));
    let history = s.profile.join("History");
    let result = s.cleanup(std::slice::from_ref(&history), true, chrome_open());
    assert!(result.done.is_empty());
    let key = history.to_string_lossy().into_owned();
    assert_eq!(result.refused, vec![key.clone()]);
    assert_eq!(result.reasons.get(&key), Some(&FailReason::InUse));
    assert!(history.exists());
}

#[test]
fn a_cleanup_takes_the_group_and_nothing_else() {
    let s = Sandbox::new("clean");
    let done = s.clean(
        &[s.profile.join("History"), s.profile.join("Network/Cookies")],
        true,
        RunningApps::default(),
    );
    assert_eq!(done.len(), 2);
    for gone in ["History", "History-journal", "Network/Cookies"] {
        assert!(!s.profile.join(gone).exists(), "{gone}");
    }
    for kept in ["Login Data", "Bookmarks", "Preferences"] {
        assert!(s.profile.join(kept).exists(), "{kept}");
    }
}

#[test]
fn passwords_and_bookmarks_are_refused_even_when_asked() {
    let s = Sandbox::new("asked");
    let kept = [s.profile.join("Login Data"), s.profile.join("Bookmarks")];
    for privacy in [true, false] {
        let result = s.cleanup(&kept, privacy, RunningApps::default());
        assert!(result.done.is_empty(), "privacy: {privacy}");
        assert_eq!(result.refused.len(), kept.len(), "privacy: {privacy}");
        assert_eq!(result.reasons.len(), kept.len(), "every refusal says why");
    }
    for path in &kept {
        assert!(path.exists(), "{path:?}");
    }
}
