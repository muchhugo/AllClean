//! The optional privacy cleanup: browser history, cookies and the lists of recent items.
//!
//! It is off unless the person turns it on in Settings, nothing in it is ever ticked on its
//! own, and a browser's files are only offered while that browser is closed. Only the exact
//! files named here are ever offered, one group per browser profile and kind, so saved
//! passwords, bookmarks, extensions and autofill always stay. The scan lists what [`discover`]
//! finds; a cleanup finds the same group again with [`clean`] and removes only its files.

use std::io;
use std::path::{Path, PathBuf};

use crate::apps::InstalledApps;
use crate::fsutil::{self, children, is_real_dir};
use crate::guard::Guard;
use crate::l10n::Lang;
use crate::model::{FailReason, PrivacyInfo, PrivacyKind};

/// The system whose folder layout to look for. Tests pick each one on any system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// Chrome, Edge, Brave, Vivaldi, Arc, Opera and Chromium itself.
    Chromium,
    Firefox,
}

/// A browser on one system: where its profiles are, from the home folder, and the names
/// it runs under, to tell whether it is open.
struct Browser {
    name: &'static str,
    family: Family,
    /// Chromium: the "User Data" folders, each holding profile folders (or being one, for
    /// Opera). Firefox: the folders holding its profile folders.
    roots: &'static [&'static str],
    /// Firefox: the folders holding each profile's cache, apart from the profile.
    cache_roots: &'static [&'static str],
    /// Bundle ids and process names, as [`InstalledApps::is_running`] takes them.
    running: &'static [&'static str],
}

const MAC_BROWSERS: &[Browser] = &[
    Browser {
        name: "Google Chrome",
        family: Family::Chromium,
        roots: &["Library/Application Support/Google/Chrome"],
        cache_roots: &[],
        running: &["com.google.Chrome", "Google Chrome"],
    },
    Browser {
        name: "Microsoft Edge",
        family: Family::Chromium,
        roots: &["Library/Application Support/Microsoft Edge"],
        cache_roots: &[],
        running: &["com.microsoft.edgemac", "Microsoft Edge"],
    },
    Browser {
        name: "Brave",
        family: Family::Chromium,
        roots: &["Library/Application Support/BraveSoftware/Brave-Browser"],
        cache_roots: &[],
        running: &["com.brave.Browser", "Brave Browser"],
    },
    Browser {
        name: "Vivaldi",
        family: Family::Chromium,
        roots: &["Library/Application Support/Vivaldi"],
        cache_roots: &[],
        running: &["com.vivaldi.Vivaldi", "Vivaldi"],
    },
    Browser {
        name: "Arc",
        family: Family::Chromium,
        roots: &["Library/Application Support/Arc/User Data"],
        cache_roots: &[],
        running: &["company.thebrowser.Browser", "Arc"],
    },
    Browser {
        name: "Opera",
        family: Family::Chromium,
        roots: &["Library/Application Support/com.operasoftware.Opera"],
        cache_roots: &[],
        running: &["com.operasoftware.Opera", "Opera"],
    },
    Browser {
        name: "Chromium",
        family: Family::Chromium,
        roots: &["Library/Application Support/Chromium"],
        cache_roots: &[],
        running: &["org.chromium.Chromium", "Chromium"],
    },
    Browser {
        name: "Firefox",
        family: Family::Firefox,
        roots: &["Library/Application Support/Firefox/Profiles"],
        cache_roots: &["Library/Caches/Firefox/Profiles"],
        running: &[
            "org.mozilla.firefox",
            "org.mozilla.firefoxdeveloperedition",
            "org.mozilla.nightly",
            "Firefox",
            "Firefox Developer Edition",
            "Firefox Nightly",
        ],
    },
];

/// Windows gives process names without ".exe". Chromium runs as chrome.exe too.
const WINDOWS_BROWSERS: &[Browser] = &[
    Browser {
        name: "Google Chrome",
        family: Family::Chromium,
        roots: &["AppData/Local/Google/Chrome/User Data"],
        cache_roots: &[],
        running: &["chrome"],
    },
    Browser {
        name: "Microsoft Edge",
        family: Family::Chromium,
        roots: &["AppData/Local/Microsoft/Edge/User Data"],
        cache_roots: &[],
        running: &["msedge"],
    },
    Browser {
        name: "Brave",
        family: Family::Chromium,
        roots: &["AppData/Local/BraveSoftware/Brave-Browser/User Data"],
        cache_roots: &[],
        running: &["brave"],
    },
    Browser {
        name: "Vivaldi",
        family: Family::Chromium,
        roots: &["AppData/Local/Vivaldi/User Data"],
        cache_roots: &[],
        running: &["vivaldi"],
    },
    Browser {
        name: "Opera",
        family: Family::Chromium,
        roots: &[
            "AppData/Roaming/Opera Software/Opera Stable",
            "AppData/Roaming/Opera Software/Opera GX Stable",
        ],
        cache_roots: &[],
        running: &["opera"],
    },
    Browser {
        name: "Chromium",
        family: Family::Chromium,
        roots: &["AppData/Local/Chromium/User Data"],
        cache_roots: &[],
        running: &["chrome", "chromium"],
    },
    Browser {
        name: "Firefox",
        family: Family::Firefox,
        roots: &["AppData/Roaming/Mozilla/Firefox/Profiles"],
        cache_roots: &["AppData/Local/Mozilla/Firefox/Profiles"],
        running: &["firefox"],
    },
];

/// Linux gives the short process name the kernel keeps (15 letters at most): Chrome and
/// some Chromium builds both run as "chrome", so either one open counts for both.
const LINUX_BROWSERS: &[Browser] = &[
    Browser {
        name: "Google Chrome",
        family: Family::Chromium,
        roots: &[".config/google-chrome"],
        cache_roots: &[],
        running: &["chrome", "google-chrome"],
    },
    Browser {
        name: "Microsoft Edge",
        family: Family::Chromium,
        roots: &[".config/microsoft-edge"],
        cache_roots: &[],
        running: &["msedge", "microsoft-edge"],
    },
    Browser {
        name: "Brave",
        family: Family::Chromium,
        roots: &[".config/BraveSoftware/Brave-Browser"],
        cache_roots: &[],
        running: &["brave", "brave-browser"],
    },
    Browser {
        name: "Vivaldi",
        family: Family::Chromium,
        roots: &[".config/vivaldi"],
        cache_roots: &[],
        running: &["vivaldi-bin", "vivaldi"],
    },
    Browser {
        name: "Opera",
        family: Family::Chromium,
        roots: &[".config/opera"],
        cache_roots: &[],
        running: &["opera"],
    },
    Browser {
        name: "Chromium",
        family: Family::Chromium,
        roots: &[".config/chromium", "snap/chromium/common/chromium"],
        cache_roots: &[],
        running: &["chromium", "chromium-browse", "chrome"],
    },
    Browser {
        name: "Firefox",
        family: Family::Firefox,
        roots: &[
            ".mozilla/firefox",
            "snap/firefox/common/.mozilla/firefox",
            ".var/app/org.mozilla.firefox/.mozilla/firefox",
        ],
        cache_roots: &[
            ".cache/mozilla/firefox",
            "snap/firefox/common/.cache/mozilla/firefox",
            ".var/app/org.mozilla.firefox/cache/mozilla/firefox",
        ],
        running: &["firefox", "firefox-bin", "firefox-esr"],
    },
];

const SAFARI_RUNNING: &[&str] = &["com.apple.Safari", "Safari"];

/// The files of a Chromium profile's history: the database and its journal. Favicons,
/// bookmarks and passwords are other files and stay.
const CHROMIUM_HISTORY: &[&str] = &["History", "History-journal"];
/// Cookies moved to the Network folder in newer versions; both places are checked.
const CHROMIUM_COOKIES: &[&str] = &[
    "Network/Cookies",
    "Network/Cookies-journal",
    "Cookies",
    "Cookies-journal",
];
const FIREFOX_COOKIES: &[&str] = &["cookies.sqlite", "cookies.sqlite-wal", "cookies.sqlite-shm"];
const FIREFOX_CACHE: &str = "cache2";
const SAFARI_HISTORY: &[&str] = &[
    "History.db",
    "History.db-wal",
    "History.db-shm",
    "History.db-lock",
];
/// macOS keeps its lists of recent files here, one list per app in the subfolder.
const MAC_SHARED_FILE_LISTS: &str = "Library/Application Support/com.apple.sharedfilelist";
const MAC_APP_RECENTS: &str = "com.apple.LSSharedFileList.ApplicationRecentDocuments";
const WINDOWS_RECENT: &str = "AppData/Roaming/Microsoft/Windows/Recent";
const LINUX_RECENT: &str = ".local/share/recently-used.xbel";

/// Exact file names the privacy cleanup may remove. Lists of recent items are matched by
/// their extension instead: Windows shortcuts and macOS shared file lists.
const OFFERED_NAMES: &[&str] = &[
    "History",
    "History-journal",
    "Cookies",
    "Cookies-journal",
    "cookies.sqlite",
    "cookies.sqlite-wal",
    "cookies.sqlite-shm",
    FIREFOX_CACHE,
    "History.db",
    "History.db-wal",
    "History.db-shm",
    "History.db-lock",
    "recently-used.xbel",
];
const OFFERED_EXTENSIONS: &[&str] = &["lnk", "sfl", "sfl2", "sfl3"];

/// True for a file name the privacy cleanup may remove. Anything else, like `Login Data`,
/// `Bookmarks` or `logins.json`, is never offered, even when asked for.
pub fn is_offered_name(name: &str) -> bool {
    OFFERED_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
        || Path::new(name).extension().is_some_and(|ext| {
            OFFERED_EXTENSIONS
                .iter()
                .any(|e| e.eq_ignore_ascii_case(&ext.to_string_lossy()))
        })
}

/// One thing the privacy cleanup can clear: the history of one browser profile, its
/// cookies, a Firefox profile's cache or the system's recent items.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The path the item is listed and asked for by.
    pub path: PathBuf,
    /// What goes when it is cleaned: files that are there now, all inside the home folder.
    pub files: Vec<PathBuf>,
    pub kind: PrivacyKind,
    /// The browser and its profile ("Google Chrome (Ana)"). Empty for the system's lists.
    pub owner: String,
    /// The names its browser runs under. Empty for the system's lists.
    pub running: &'static [&'static str],
}

impl Found {
    /// The browser is open now, so its files are in use and would come back.
    pub fn is_open(&self, apps: &InstalledApps) -> bool {
        self.running.iter().any(|key| apps.is_running(key))
    }

    pub fn info(&self, lang: Lang) -> PrivacyInfo {
        PrivacyInfo {
            kind: self.kind,
            owner: self.owner.clone(),
            loss: self.loss(lang),
        }
    }

    /// The item's name on the list.
    pub fn name(&self, lang: Lang) -> String {
        let what = match self.kind {
            PrivacyKind::History => lang.tr("Histórico", "History", "Historial"),
            PrivacyKind::Cookies => "Cookies",
            PrivacyKind::Cache => lang.tr("Cache", "Cache", "Caché"),
            PrivacyKind::RecentItems => {
                return lang
                    .tr("Itens recentes", "Recent items", "Elementos recientes")
                    .to_string();
            }
        };
        format!("{what}: {}", self.owner)
    }

    /// One line on what it holds and what stays, shown with the item.
    pub fn note(&self, lang: Lang) -> &'static str {
        match self.kind {
            PrivacyKind::History => lang.tr(
                "Os sites que você visitou. Favoritos e senhas salvas ficam.",
                "The sites you visited. Bookmarks and saved passwords stay.",
                "Los sitios que visitaste. Los marcadores y las contraseñas guardadas se quedan.",
            ),
            PrivacyKind::Cookies => lang.tr(
                "Você sai de todos os sites neste perfil. Senhas salvas e favoritos ficam.",
                "Signs you out of every site in this profile. Saved passwords and bookmarks stay.",
                "Cierras sesión en todos los sitios de este perfil. Las contraseñas guardadas y los marcadores se quedan.",
            ),
            PrivacyKind::Cache => lang.tr(
                "Páginas guardadas para abrir mais rápido. O navegador baixa de novo.",
                "Pages saved to open faster. The browser downloads them again.",
                "Páginas guardadas para abrir más rápido. El navegador las descarga de nuevo.",
            ),
            PrivacyKind::RecentItems => lang.tr(
                "As listas de arquivos abertos há pouco. Os arquivos ficam.",
                "The lists of files you opened lately. The files themselves stay.",
                "Las listas de archivos abiertos hace poco. Los archivos se quedan.",
            ),
        }
    }

    /// Shown in place of the note while the browser is open.
    pub fn close_first(&self, lang: Lang) -> String {
        let name = self.browser_name();
        lang.tr(
            &format!("Feche o {name} para limpar."),
            &format!("Close {name} to clean this."),
            &format!("Cierra {name} para limpiar esto."),
        )
        .to_string()
    }

    /// The browser alone, without the profile.
    fn browser_name(&self) -> &str {
        self.owner
            .split_once(" (")
            .map_or(self.owner.as_str(), |(name, _)| name)
    }

    /// What the person loses, said before they clean.
    fn loss(&self, lang: Lang) -> String {
        let owner = &self.owner;
        match self.kind {
            PrivacyKind::Cookies => lang
                .tr(
                    &format!("Você vai sair de todos os sites no {owner}."),
                    &format!("You'll be signed out of every site in {owner}."),
                    &format!("Cerrarás sesión en todos los sitios en {owner}."),
                )
                .to_string(),
            PrivacyKind::History => lang
                .tr(
                    &format!("O histórico do {owner} será apagado."),
                    &format!("The history of {owner} will be erased."),
                    &format!("Se borrará el historial de {owner}."),
                )
                .to_string(),
            PrivacyKind::Cache => lang
                .tr(
                    &format!("O {owner} vai baixar de novo as páginas que guardou."),
                    &format!("{owner} will download the pages it kept again."),
                    &format!("{owner} volverá a descargar las páginas que guardó."),
                )
                .to_string(),
            PrivacyKind::RecentItems => lang
                .tr(
                    "As listas de itens recentes vão ficar vazias.",
                    "The lists of recent items will be empty.",
                    "Las listas de elementos recientes quedarán vacías.",
                )
                .to_string(),
        }
    }
}

/// Everything the privacy cleanup can offer in `home`, laid out as on `os`. Only reads.
pub fn discover(home: &Path, os: Os) -> Vec<Found> {
    let browsers = match os {
        Os::Mac => MAC_BROWSERS,
        Os::Windows => WINDOWS_BROWSERS,
        Os::Linux => LINUX_BROWSERS,
    };
    let mut found = Vec::new();
    for browser in browsers {
        match browser.family {
            Family::Chromium => found.extend(chromium(home, browser)),
            Family::Firefox => found.extend(firefox(home, browser)),
        }
    }
    if os == Os::Mac {
        found.extend(safari(home));
    }
    found.extend(recent_items(home, os));
    found
}

/// The group `path` stands for, found again the way the scan found it. None when it is
/// not something the privacy cleanup offers, or its files are gone.
pub fn find(home: &Path, os: Os, path: &Path) -> Option<Found> {
    discover(home, os).into_iter().find(|f| f.path == path)
}

/// What became of one privacy item asked to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Its files were already gone.
    Missing,
    /// Not something this cleanup offers, a file the guard won't allow, or its browser is
    /// open, as the reason says.
    Refused(FailReason),
    /// Some file could not be removed.
    Failed,
}

/// Removes the files of the privacy item at `path` with `remove`, after checking each one
/// with the guard and that its browser is closed. Nothing goes unless every file may.
pub fn clean(
    path: &Path,
    home: &Path,
    os: Os,
    guard: &Guard,
    apps: &InstalledApps,
    remove: &dyn Fn(&Path) -> io::Result<()>,
) -> Outcome {
    let Some(found) = find(home, os, path) else {
        return if fsutil::exists(path) {
            Outcome::Refused(FailReason::OutsidePlaces)
        } else {
            Outcome::Missing
        };
    };
    if found.is_open(apps) {
        return Outcome::Refused(FailReason::InUse);
    }
    let blocked: Vec<&PathBuf> = found
        .files
        .iter()
        .filter(|f| !guard.allows_privacy_file(f))
        .collect();
    if guard.is_protected(path) || blocked.iter().any(|f| guard.is_protected(f)) {
        return Outcome::Refused(FailReason::Protected);
    }
    if !blocked.is_empty() {
        return Outcome::Refused(FailReason::OutsidePlaces);
    }
    let failed = found
        .files
        .iter()
        .filter(|f| remove(f).is_err() && fsutil::exists(f))
        .count();
    if failed == 0 {
        Outcome::Done
    } else {
        Outcome::Failed
    }
}

/// The files among `names` (relative to `dir`) that are there now.
fn present(dir: &Path, names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| dir.join(name))
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
        .collect()
}

fn chromium(home: &Path, browser: &'static Browser) -> Vec<Found> {
    let mut found = Vec::new();
    for root in browser.roots {
        let root = home.join(root);
        if !is_real_dir(&root) {
            continue;
        }
        let names = chromium_profile_names(&root);
        let mut profiles = vec![root.clone()];
        profiles.extend(children(&root).into_iter().filter(|p| is_real_dir(p)));
        for profile in profiles {
            // Each profile has its own Preferences; "System Profile" is Chrome's own.
            if !profile.join("Preferences").is_file()
                || fsutil::file_name(&profile) == "System Profile"
            {
                continue;
            }
            let owner = chromium_owner(browser.name, &root, &profile, &names);
            let history = present(&profile, CHROMIUM_HISTORY);
            if history.first() == Some(&profile.join(CHROMIUM_HISTORY[0])) {
                found.push(Found {
                    path: profile.join(CHROMIUM_HISTORY[0]),
                    files: history,
                    kind: PrivacyKind::History,
                    owner: owner.clone(),
                    running: browser.running,
                });
            }
            let cookies = present(&profile, CHROMIUM_COOKIES);
            let main = [CHROMIUM_COOKIES[0], CHROMIUM_COOKIES[2]]
                .iter()
                .map(|name| profile.join(name))
                .find(|p| cookies.contains(p));
            if let Some(main) = main {
                found.push(Found {
                    path: main,
                    files: cookies,
                    kind: PrivacyKind::Cookies,
                    owner,
                    running: browser.running,
                });
            }
        }
    }
    found
}

/// "Google Chrome (Ana)": the browser with the profile's own name, from the browser's
/// "Local State" file, or the folder's name. A browser with one folder for all is just its name.
fn chromium_owner(browser: &str, root: &Path, profile: &Path, names: &serde_json::Value) -> String {
    if profile == root {
        return browser.to_string();
    }
    let folder = fsutil::file_name(profile);
    let name = names
        .get(&folder)
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .map(str::trim)
        .filter(|n| !n.is_empty() && n.chars().count() <= 60)
        .unwrap_or(&folder);
    format!("{browser} ({name})")
}

/// The profiles' names a Chromium browser keeps in "Local State", by folder. Read only when
/// small, so a broken file can't slow the scan down.
fn chromium_profile_names(root: &Path) -> serde_json::Value {
    let path = root.join("Local State");
    let small = std::fs::metadata(&path).is_ok_and(|m| m.len() < 4_000_000);
    small
        .then(|| std::fs::read(&path).ok())
        .flatten()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|state| state.pointer("/profile/info_cache").cloned())
        .unwrap_or(serde_json::Value::Null)
}

/// "abcd1234.default-release" reads as "default-release".
fn firefox_owner(profile: &Path) -> String {
    let folder = fsutil::file_name(profile);
    let label = folder
        .split_once('.')
        .map_or(folder.as_str(), |(_, rest)| rest);
    format!("Firefox ({label})")
}

/// Firefox's cookies, and its cache where it is kept apart from the profile. Its history
/// shares a file with the bookmarks, so it is never offered: only Firefox itself can clear it.
fn firefox(home: &Path, browser: &'static Browser) -> Vec<Found> {
    let mut found = Vec::new();
    for root in browser.roots {
        for profile in children(&home.join(root)) {
            let files = present(&profile, FIREFOX_COOKIES);
            let main = profile.join(FIREFOX_COOKIES[0]);
            if is_real_dir(&profile) && files.contains(&main) {
                found.push(Found {
                    path: main,
                    files,
                    kind: PrivacyKind::Cookies,
                    owner: firefox_owner(&profile),
                    running: browser.running,
                });
            }
        }
    }
    for root in browser.cache_roots {
        for profile in children(&home.join(root)) {
            let cache = profile.join(FIREFOX_CACHE);
            if is_real_dir(&profile) && is_real_dir(&cache) {
                found.push(Found {
                    path: cache.clone(),
                    files: vec![cache],
                    kind: PrivacyKind::Cache,
                    owner: firefox_owner(&profile),
                    running: browser.running,
                });
            }
        }
    }
    found
}

/// Safari's history, only when this app may read it: macOS asks for Full Disk Access first.
fn safari(home: &Path) -> Option<Found> {
    let dir = home.join("Library/Safari");
    let main = dir.join(SAFARI_HISTORY[0]);
    std::fs::File::open(&main).ok()?;
    Some(Found {
        path: main,
        files: present(&dir, SAFARI_HISTORY),
        kind: PrivacyKind::History,
        owner: "Safari".to_string(),
        running: SAFARI_RUNNING,
    })
}

/// The system's lists of recently opened files. The files themselves are never touched.
fn recent_items(home: &Path, os: Os) -> Option<Found> {
    let (path, files) = match os {
        Os::Mac => {
            let dir = home.join(MAC_SHARED_FILE_LISTS);
            let mut files: Vec<PathBuf> = children(&dir)
                .into_iter()
                .filter(|p| fsutil::file_name(p).contains("RecentDocuments"))
                .collect();
            files.extend(children(&dir.join(MAC_APP_RECENTS)));
            (dir, files)
        }
        Os::Windows => {
            let dir = home.join(WINDOWS_RECENT);
            let files = children(&dir)
                .into_iter()
                .filter(|p| fsutil::extension(p) == "lnk")
                .collect();
            (dir, files)
        }
        Os::Linux => {
            let file = home.join(LINUX_RECENT);
            (file.clone(), vec![file])
        }
    };
    let files: Vec<PathBuf> = files
        .into_iter()
        .filter(|p| {
            std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file())
                && is_offered_name(&fsutil::file_name(p))
        })
        .collect();
    (!files.is_empty()).then(|| Found {
        path,
        files,
        kind: PrivacyKind::RecentItems,
        owner: String::new(),
        running: &[],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rule, RuleKind, RunningApps};
    use crate::options::Exclusions;

    /// Where each browser keeps its things on `os`, from the home folder.
    struct Layout {
        chrome: &'static str,
        opera: &'static str,
        firefox: &'static str,
        firefox_cache: &'static str,
    }

    fn layout(os: Os) -> Layout {
        match os {
            Os::Mac => Layout {
                chrome: "Library/Application Support/Google/Chrome",
                opera: "Library/Application Support/com.operasoftware.Opera",
                firefox: "Library/Application Support/Firefox/Profiles",
                firefox_cache: "Library/Caches/Firefox/Profiles",
            },
            Os::Windows => Layout {
                chrome: "AppData/Local/Google/Chrome/User Data",
                opera: "AppData/Roaming/Opera Software/Opera Stable",
                firefox: "AppData/Roaming/Mozilla/Firefox/Profiles",
                firefox_cache: "AppData/Local/Mozilla/Firefox/Profiles",
            },
            Os::Linux => Layout {
                chrome: ".config/google-chrome",
                opera: ".config/opera",
                firefox: ".mozilla/firefox",
                firefox_cache: ".cache/mozilla/firefox",
            },
        }
    }

    fn file(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"data").unwrap();
    }

    /// Files a profile holds that must never go: passwords, their keys, bookmarks, autofill.
    const KEPT: &[&str] = &[
        "Login Data",
        "Login Data-journal",
        "Bookmarks",
        "Web Data",
        "logins.json",
        "key4.db",
        "places.sqlite",
        "formhistory.sqlite",
    ];

    /// A fake home folder laid out as on `os`, with two Chrome profiles (one named in Local
    /// State), Opera's single profile, a Firefox profile with its cache and the system's
    /// recent items. Every profile also holds the files that must stay.
    struct Home {
        base: PathBuf,
        home: PathBuf,
    }

    impl Home {
        fn new(name: &str, os: Os) -> Home {
            let base = std::env::temp_dir().join(format!(
                "allclean-privacy-{name}-{os:?}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&base);
            let home = base.join("home");
            let l = layout(os);
            let chrome = home.join(l.chrome);
            file(&chrome.join("Local State"));
            std::fs::write(
                chrome.join("Local State"),
                br#"{"profile":{"info_cache":{"Default":{"name":"Ana"}}}}"#,
            )
            .unwrap();
            for profile in ["Default", "Profile 1"] {
                let p = chrome.join(profile);
                for name in [
                    "Preferences",
                    "History",
                    "History-journal",
                    "Network/Cookies",
                ] {
                    file(&p.join(name));
                }
                for kept in KEPT {
                    file(&p.join(kept));
                }
                std::fs::create_dir_all(p.join("Extensions/abc")).unwrap();
            }
            // A folder without Preferences is not a profile.
            file(&chrome.join("Crashpad/History"));
            let opera = home.join(l.opera);
            for name in [
                "Preferences",
                "History",
                "Cookies",
                "Login Data",
                "Bookmarks",
            ] {
                file(&opera.join(name));
            }
            let firefox = home.join(l.firefox).join("abcd1234.default-release");
            for name in ["prefs.js", "cookies.sqlite", "cookies.sqlite-wal"] {
                file(&firefox.join(name));
            }
            for kept in KEPT {
                file(&firefox.join(kept));
            }
            file(
                &home
                    .join(l.firefox_cache)
                    .join("abcd1234.default-release/cache2/entries/A1"),
            );
            match os {
                Os::Mac => {
                    let lists = home.join(MAC_SHARED_FILE_LISTS);
                    file(&lists.join("com.apple.LSSharedFileList.RecentDocuments.sfl3"));
                    file(&lists.join("com.apple.LSSharedFileList.FavoriteItems.sfl3"));
                    file(&lists.join(MAC_APP_RECENTS).join("com.apple.preview.sfl3"));
                    file(&home.join("Library/Safari/History.db"));
                    file(&home.join("Library/Safari/Bookmarks.plist"));
                }
                Os::Windows => {
                    let recent = home.join(WINDOWS_RECENT);
                    file(&recent.join("report.docx.lnk"));
                    file(&recent.join("desktop.ini"));
                    file(&recent.join("AutomaticDestinations/1.automaticDestinations-ms"));
                }
                Os::Linux => file(&home.join(LINUX_RECENT)),
            }
            Home { base, home }
        }

        fn at(&self, rel: &str) -> PathBuf {
            self.home.join(rel)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.base);
        }
    }

    fn guard(home: &Path, rules: &[Rule]) -> Guard {
        Guard::new(
            Exclusions::new(rules, home),
            home,
            &home.join("no-such-temp"),
        )
    }

    fn running(names: &[&str], ids: &[&str]) -> InstalledApps {
        InstalledApps::running_only(&RunningApps {
            bundle_ids: ids.iter().map(|s| s.to_string()).collect(),
            names: names.iter().map(|s| s.to_string()).collect(),
        })
    }

    fn kinds_at(found: &[Found], path: &Path) -> Vec<PrivacyKind> {
        found
            .iter()
            .filter(|f| f.path == path)
            .map(|f| f.kind)
            .collect()
    }

    #[test]
    fn finds_each_profile_on_each_system() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let h = Home::new("profiles", os);
            let l = layout(os);
            let found = discover(&h.home, os);
            let chrome = h.at(l.chrome);
            for profile in ["Default", "Profile 1"] {
                let history = chrome.join(profile).join("History");
                assert_eq!(kinds_at(&found, &history), [PrivacyKind::History], "{os:?}");
                let cookies = chrome.join(profile).join("Network/Cookies");
                assert_eq!(kinds_at(&found, &cookies), [PrivacyKind::Cookies], "{os:?}");
            }
            let default = found
                .iter()
                .find(|f| f.path == chrome.join("Default/History"))
                .unwrap();
            assert_eq!(default.owner, "Google Chrome (Ana)", "{os:?}");
            assert_eq!(
                default.files,
                [
                    chrome.join("Default/History"),
                    chrome.join("Default/History-journal")
                ]
            );
            let other = found
                .iter()
                .find(|f| f.path == chrome.join("Profile 1/History"))
                .unwrap();
            assert_eq!(other.owner, "Google Chrome (Profile 1)", "{os:?}");
            assert!(kinds_at(&found, &chrome.join("Crashpad/History")).is_empty());

            let opera = h.at(l.opera);
            assert_eq!(
                kinds_at(&found, &opera.join("History")),
                [PrivacyKind::History]
            );
            assert_eq!(
                kinds_at(&found, &opera.join("Cookies")),
                [PrivacyKind::Cookies]
            );

            let firefox = h.at(l.firefox).join("abcd1234.default-release");
            let cookies = found
                .iter()
                .find(|f| f.path == firefox.join("cookies.sqlite"))
                .expect("Firefox cookies");
            assert_eq!(cookies.owner, "Firefox (default-release)");
            assert_eq!(cookies.files.len(), 2, "{os:?}");
            let cache = h
                .at(l.firefox_cache)
                .join("abcd1234.default-release/cache2");
            assert_eq!(kinds_at(&found, &cache), [PrivacyKind::Cache], "{os:?}");
            // Firefox keeps history with the bookmarks: never offered.
            assert!(
                !found
                    .iter()
                    .any(|f| f.owner.starts_with("Firefox") && f.kind == PrivacyKind::History),
                "{os:?}"
            );

            let recent: Vec<&Found> = found
                .iter()
                .filter(|f| f.kind == PrivacyKind::RecentItems)
                .collect();
            assert_eq!(recent.len(), 1, "{os:?}");
            let names: Vec<String> = recent[0]
                .files
                .iter()
                .map(|p| fsutil::file_name(p))
                .collect();
            match os {
                Os::Mac => {
                    assert_eq!(recent[0].path, h.at(MAC_SHARED_FILE_LISTS));
                    assert!(names.contains(&"com.apple.preview.sfl3".to_string()));
                    assert!(names.iter().any(|n| n.contains("RecentDocuments")));
                    assert!(!names.iter().any(|n| n.contains("FavoriteItems")));
                    let safari = h.at("Library/Safari/History.db");
                    assert_eq!(kinds_at(&found, &safari), [PrivacyKind::History]);
                }
                Os::Windows => assert_eq!(names, ["report.docx.lnk"]),
                Os::Linux => assert_eq!(names, ["recently-used.xbel"]),
            }
        }
    }

    #[test]
    fn firefox_in_a_snap_is_found_on_linux() {
        let h = Home::new("snap", Os::Linux);
        let profile = h.at("snap/firefox/common/.mozilla/firefox/x.default");
        file(&profile.join("cookies.sqlite"));
        let found = discover(&h.home, Os::Linux);
        assert_eq!(
            kinds_at(&found, &profile.join("cookies.sqlite")),
            [PrivacyKind::Cookies]
        );
    }

    #[test]
    fn passwords_bookmarks_and_autofill_are_never_offered() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let h = Home::new("kept", os);
            let found = discover(&h.home, os);
            assert!(!found.is_empty());
            for f in &found {
                for path in f.files.iter().chain([&f.path]) {
                    let name = fsutil::file_name(path);
                    assert!(
                        !KEPT.contains(&name.as_str()) && name != "Bookmarks.plist",
                        "{os:?}: {path:?}"
                    );
                    assert!(!path.components().any(|c| c.as_os_str() == "Extensions"));
                }
            }
            for kept in KEPT.iter().chain(&["Bookmarks.plist", "Extensions"]) {
                assert!(!is_offered_name(kept), "{kept}");
            }
            // Asked for by name, they are refused and stay.
            let g = guard(&h.home, &[]);
            let l = layout(os);
            let apps = running(&[], &[]);
            for kept in KEPT {
                for dir in [
                    h.at(l.chrome).join("Default"),
                    h.at(l.firefox).join("abcd1234.default-release"),
                ] {
                    let path = dir.join(kept);
                    assert!(!g.allows_privacy_file(&path), "{path:?}");
                    assert!(!g.allows(&path), "{path:?}");
                    let outcome =
                        clean(&path, &h.home, os, &g, &apps, &|p| std::fs::remove_file(p));
                    assert_eq!(
                        outcome,
                        Outcome::Refused(FailReason::OutsidePlaces),
                        "{path:?}"
                    );
                    assert!(path.exists(), "{path:?}");
                }
            }
        }
    }

    #[test]
    fn an_open_browser_keeps_its_files() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let h = Home::new("open", os);
            let l = layout(os);
            let history = h.at(l.chrome).join("Default/History");
            let found = find(&h.home, os, &history).unwrap();
            let chrome_open = match os {
                Os::Mac => running(&["Google Chrome"], &["com.google.Chrome"]),
                Os::Windows | Os::Linux => running(&["chrome"], &[]),
            };
            assert!(found.is_open(&chrome_open), "{os:?}");
            assert!(!found.is_open(&running(&["Finder", "bash"], &["com.apple.finder"])));
            let firefox_open = match os {
                Os::Mac => running(&[], &["org.mozilla.firefox"]),
                Os::Windows => running(&["firefox"], &[]),
                Os::Linux => running(&["firefox-bin"], &[]),
            };
            assert!(!found.is_open(&firefox_open), "{os:?}: another browser");

            let g = guard(&h.home, &[]);
            let remove = |p: &Path| std::fs::remove_file(p);
            assert_eq!(
                clean(&history, &h.home, os, &g, &chrome_open, &remove),
                Outcome::Refused(FailReason::InUse)
            );
            assert!(history.exists());
            assert_eq!(
                clean(&history, &h.home, os, &g, &firefox_open, &remove),
                Outcome::Done
            );
            assert!(!history.exists());
            assert!(!history.with_file_name("History-journal").exists());
            assert!(history.with_file_name("Login Data").exists());
            assert!(history.with_file_name("Bookmarks").exists());
            assert_eq!(
                clean(&history, &h.home, os, &g, &firefox_open, &remove),
                Outcome::Missing
            );
        }
    }

    #[test]
    fn firefox_cookies_go_but_the_rest_of_its_profile_stays() {
        for os in [Os::Mac, Os::Windows, Os::Linux] {
            let h = Home::new("firefox", os);
            let profile = h.at(layout(os).firefox).join("abcd1234.default-release");
            let cookies = profile.join("cookies.sqlite");
            let g = guard(&h.home, &[]);
            // The profile is a kept place: only this cleanup may reach the cookies in it.
            assert!(!g.allows(&cookies), "{os:?}");
            assert!(g.allows_privacy_file(&cookies), "{os:?}");
            assert!(!g.allows_privacy_file(&profile.join("prefs.js")), "{os:?}");
            let outcome = clean(&cookies, &h.home, os, &g, &running(&[], &[]), &|p| {
                std::fs::remove_file(p)
            });
            assert_eq!(outcome, Outcome::Done, "{os:?}");
            assert!(!cookies.exists() && !profile.join("cookies.sqlite-wal").exists());
            for kept in KEPT.iter().chain(&["prefs.js"]) {
                assert!(profile.join(kept).exists(), "{os:?}: {kept}");
            }
        }
    }

    #[test]
    fn never_delete_rules_and_kept_places_still_hold() {
        let os = Os::Linux;
        let h = Home::new("rules", os);
        let profile = h.at(layout(os).chrome).join("Default");
        let rules = [Rule {
            kind: RuleKind::Path,
            value: profile.to_string_lossy().into_owned(),
            note: String::new(),
        }];
        let g = guard(&h.home, &rules);
        let history = profile.join("History");
        assert!(!g.allows_privacy_file(&history));
        let outcome = clean(&history, &h.home, os, &g, &running(&[], &[]), &|p| {
            std::fs::remove_file(p)
        });
        assert_eq!(outcome, Outcome::Refused(FailReason::Protected));
        assert!(history.exists());

        let g = guard(&h.home, &[]);
        for path in [
            h.at(".ssh/History"),
            h.at(".gnupg/Cookies"),
            h.at(".local/share/keyrings/Cookies"),
            h.at("History"),
            PathBuf::from("/etc/History"),
            h.at(".config/google-chrome/Default/../../.ssh/History"),
        ] {
            assert!(!g.allows_privacy_file(&path), "{path:?}");
        }
        assert!(g.allows_privacy_file(&history));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_home_folder_is_refused() {
        let os = Os::Linux;
        let h = Home::new("link", os);
        let outside = h.base.join("outside/Default");
        file(&outside.join("History"));
        file(&outside.join("Preferences"));
        let chrome = h.at(layout(os).chrome);
        std::os::unix::fs::symlink(&outside, chrome.join("Elsewhere")).unwrap();
        let g = guard(&h.home, &[]);
        let linked = chrome.join("Elsewhere/History");
        assert!(!g.allows_privacy_file(&linked));
        // Profiles are real folders: a link is never listed in the first place.
        assert!(find(&h.home, os, &linked).is_none());
        assert!(outside.join("History").exists());
    }
}
