//! Finds folders left behind by apps that are no longer installed, on Windows and Linux.
//! (macOS has its own search in the scanner, based on bundle ids in the Library.)
//!
//! A folder is a leftover only when its name matches nothing that is installed. The
//! matching is loose on purpose: a name that is close to any installed program counts
//! as installed, because offering someone's live data for deletion is far worse than
//! missing a leftover. Shared and system folders are never offered.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::apps::{self, InstalledApps, normalize};
use crate::fsutil;
use crate::l10n::Lang;

/// With fewer installed programs than this, the list could not be read and nothing is offered.
pub(crate) const MIN_KNOWN: usize = 10;
/// Shortest name compared by "contains": shorter ones would match almost anything.
const MIN_CONTAINED: usize = 4;
/// Shortest folder name that is judged at all.
const MIN_NAME: usize = 3;

/// Where a leftover was found. Tells how it is named and whether it may be moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// `%LOCALAPPDATA%`
    WindowsLocal,
    /// `%APPDATA%`
    WindowsRoaming,
    /// `%PROGRAMDATA%`: listed so the person knows, never moved.
    WindowsProgramData,
    /// `~/.config`
    LinuxConfig,
    /// `~/.cache`
    LinuxCache,
    /// `~/.local/share`
    LinuxData,
}

impl Place {
    pub fn label(self, lang: Lang) -> &'static str {
        match self {
            Place::WindowsLocal => lang.tr("dados locais", "local data", "datos locales"),
            Place::WindowsRoaming | Place::LinuxData => lang.tr("dados", "data", "datos"),
            Place::WindowsProgramData => lang.tr(
                "dados de todos os usuários",
                "data for all users",
                "datos de todos los usuarios",
            ),
            Place::LinuxConfig => lang.tr("configurações", "settings", "configuración"),
            Place::LinuxCache => lang.tr("cache", "cache", "caché"),
        }
    }

    /// Rebuilt by the app if it ever comes back.
    pub fn is_cache(self) -> bool {
        self == Place::LinuxCache
    }

    /// Outside the person's own folders: shown, but never moved.
    pub fn is_read_only(self) -> bool {
        self == Place::WindowsProgramData
    }
}

/// A folder that seems to belong to an app that is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leftover {
    pub path: PathBuf,
    /// The folder's name, as the app's name.
    pub app: String,
    pub place: Place,
}

impl Leftover {
    /// "Restos de Foo (cache)".
    pub fn display_name(&self, lang: Lang) -> String {
        let label = self.place.label(lang);
        match lang {
            Lang::Pt => format!("Restos de {} ({label})", self.app),
            Lang::En => format!("Leftovers of {} ({label})", self.app),
            Lang::Es => format!("Restos de {} ({label})", self.app),
        }
    }
}

/// Names of everything that is installed, normalized ("Visual Studio Code" -> "visualstudiocode").
#[derive(Default, Debug, Clone)]
pub struct KnownApps {
    names: HashSet<String>,
}

impl KnownApps {
    pub fn add(&mut self, raw: &str) {
        let name = normalize(raw);
        if !name.is_empty() {
            self.names.insert(name);
        }
    }

    pub fn extend_from(&mut self, apps: &InstalledApps) {
        self.names.extend(apps.names.iter().cloned());
        self.names
            .extend(apps.binaries.iter().map(|b| normalize(b)));
        for id in &apps.bundle_ids {
            self.add(id);
            self.add(&apps::friendly_name(id));
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// True when `folder` could belong to something installed. Too short or odd names count
    /// as installed, so they are never offered.
    pub fn matches(&self, folder: &str) -> bool {
        name_keys(folder).iter().any(|key| self.matches_key(key)) || self.matches_vendor(folder)
    }

    /// A folder named after the maker rather than the app ("BraveSoftware" for Brave)
    /// belongs to any installed app whose name holds one of the maker's app words.
    fn matches_vendor(&self, folder: &str) -> bool {
        let folder = normalize(folder);
        VENDOR_FOLDERS
            .iter()
            .filter(|(vendor, _)| *vendor == folder)
            .flat_map(|(_, words)| words.iter())
            .any(|word| self.names.iter().any(|known| known.contains(word)))
    }

    fn matches_key(&self, key: &str) -> bool {
        if key.len() < MIN_NAME || !key.chars().any(char::is_alphabetic) {
            return true;
        }
        self.names.iter().any(|known| {
            known == key
                || (known.len() >= MIN_CONTAINED && key.contains(known.as_str()))
                || known.contains(key)
        })
    }
}

/// Folders named after an app's maker, normalized, with words found in the names of the
/// apps that keep their data there.
const VENDOR_FOLDERS: &[(&str, &[&str])] = &[
    ("bravesoftware", &["brave"]),
    ("unity3d", &["unity"]),
    ("unitytechnologies", &["unity"]),
    ("vivaldisoftware", &["vivaldi"]),
    ("valvesoftware", &["steam"]),
    ("epicgames", &["epic", "heroic"]),
];

/// The ways a folder's name can name its app: as written, and the last part of a
/// reverse-domain id ("org.gnome.Maps" -> "Maps").
fn name_keys(folder: &str) -> Vec<String> {
    let mut keys = vec![normalize(folder)];
    if apps::looks_like_bundle_id(folder) {
        keys.push(normalize(&apps::friendly_name(folder)));
    }
    keys
}

/// Folders on Windows that hold the system's or several programs' shared parts.
const WINDOWS_SHARED: &[&str] = &[
    "microsoft",
    "microsoft_corporation",
    "microsoftedge",
    "windows",
    "windowsapps",
    "packages",
    "temp",
    "tmp",
    "programs",
    "nvidia",
    "nvidia corporation",
    "intel",
    "amd",
    "ati",
    "google",
    "mozilla",
    "apple",
    "apple computer",
    "adobe",
    "oracle",
    "java",
    "sun",
    "common files",
    "package cache",
    "packagecache",
    "d3dscache",
    "crashdumps",
    "crashreports",
    "connecteddevicesplatform",
    "comms",
    "peerdistrepub",
    "placeholdertilelogofolder",
    "publishers",
    "virtualstore",
    "history",
    "application data",
    "temporary internet files",
    "squirreltemp",
    "elevateddiagnostics",
    "diagnostics",
    "fontcache",
    "realtek",
    "dell",
    "hp",
    "hewlett-packard",
    "lenovo",
    "asus",
    "acer",
    "msi",
    "qualcomm",
    "synaptics",
    "dolby",
    "waves",
    "nuget",
    "npm",
    "npm-cache",
    "pip",
    "pnpm",
    "yarn",
    "node-gyp",
    "electron",
    "electron-builder",
    "ms-playwright",
    "cypress",
    "cef",
    "ssh",
    "gnupg",
    "start menu",
    "templates",
    "desktop",
    "documents",
    "favorites",
    "usoshared",
    "usoprivate",
    "softwaredistribution",
    "chocolatey",
    "winget",
    "regid.1991-06.com.microsoft",
];

/// Folders on Linux that belong to the desktop, the system or to tools shared by many apps.
const LINUX_SHARED: &[&str] = &[
    "dconf",
    "pulse",
    "pulseaudio",
    "pipewire",
    "wireplumber",
    "fontconfig",
    "fonts",
    "systemd",
    "environment.d",
    "keyrings",
    "mime",
    "applications",
    "icons",
    "themes",
    "sounds",
    "trash",
    "recently-used.xbel",
    "autostart",
    "menus",
    "desktop-directories",
    "session",
    "sessions",
    "ibus",
    "fcitx",
    "fcitx5",
    "dbus",
    "dbus-1",
    "at-spi",
    "at-spi2",
    "gconf",
    "gvfs",
    "gvfs-metadata",
    "tracker",
    "tracker3",
    "baloo",
    "akonadi",
    "evolution",
    "goa-1.0",
    "geoclue",
    "pki",
    "nautilus",
    "thumbnails",
    "mesa_shader_cache",
    "mesa_shader_cache_db",
    "radv_builtin_shaders",
    "nvidia",
    "vulkan",
    "babl",
    "gegl-0.4",
    "gstreamer-1.0",
    "flatpak",
    "snap",
    "containers",
    "xorg",
    "x11",
    "wayland",
    "abrt",
    "update-notifier",
    "whoopsie",
    "speech-dispatcher",
    "enchant",
    "hunspell",
    "aspell",
    "cups",
    "color-schemes",
    "kxmlgui5",
    "kservices5",
    "knewstuff3",
    "user-places.xbel",
    "mozilla",
    "google",
    "microsoft",
    "jetbrains",
    "ccache",
    "sccache",
    "pip",
    "pipenv",
    "pypoetry",
    "virtualenv",
    "yarn",
    "npm",
    "pnpm",
    "node-gyp",
    "go-build",
    "electron",
    "electron-builder",
    "ms-playwright",
    "cypress",
    "ssh",
    "gnupg",
    // Logins and tokens of command line tools, and web data shared by GNOME apps.
    "gcloud",
    "github-copilot",
    "gh",
    "glab-cli",
    "hub",
    "op",
    "rclone",
    "doctl",
    "configstore",
    "webkitgtk",
    "webkit",
];

/// Name starts that mark a desktop or system folder on Linux.
const LINUX_SHARED_PREFIXES: &[&str] = &[
    "gtk-",
    "gnome-",
    "kde",
    "plasma",
    "kwin",
    "xdg-",
    "user-dirs",
    "mimeapps",
    "qt",
    "lxqt",
    "xfce",
    "mate-",
    "cinnamon",
    "webkitgtk-",
];

fn is_shared(name: &str, list: &[&str], prefixes: &[&str]) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || lower.starts_with('{')
        || list.contains(&lower.as_str())
        || prefixes.iter().any(|p| lower.starts_with(p))
}

/// A folder of Windows itself or one that several programs share, never anyone's leftover.
pub(crate) fn is_shared_windows(name: &str) -> bool {
    is_shared(name, WINDOWS_SHARED, &["regid.", "windows"])
}

/// A folder of the Linux desktop or one that several programs share.
pub(crate) fn is_shared_linux(name: &str) -> bool {
    is_shared(name, LINUX_SHARED, LINUX_SHARED_PREFIXES)
}

/// Real folders right inside `dir` whose names match nothing installed.
fn leftovers_in(
    dir: &Path,
    place: Place,
    known: &KnownApps,
    is_shared: &dyn Fn(&str) -> bool,
) -> Vec<Leftover> {
    if !fsutil::is_real_dir(dir) {
        return Vec::new();
    }
    let mut found: Vec<Leftover> = fsutil::children(dir)
        .into_iter()
        .filter(|p| fsutil::is_real_dir(p))
        .filter_map(|path| {
            let app = fsutil::file_name(&path);
            (!is_shared(&app) && !known.matches(&app)).then_some(Leftover { path, app, place })
        })
        .collect();
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// Leftovers in `%LOCALAPPDATA%`, `%APPDATA%` and, when given, `%PROGRAMDATA%`.
pub fn windows_leftovers(
    home: &Path,
    program_data: Option<&Path>,
    known: &KnownApps,
) -> Vec<Leftover> {
    if known.len() < MIN_KNOWN {
        return Vec::new();
    }
    let shared = |name: &str| is_shared_windows(name);
    let mut found = leftovers_in(
        &home.join("AppData/Local"),
        Place::WindowsLocal,
        known,
        &shared,
    );
    found.extend(leftovers_in(
        &home.join("AppData/Roaming"),
        Place::WindowsRoaming,
        known,
        &shared,
    ));
    if let Some(dir) = program_data {
        found.extend(leftovers_in(dir, Place::WindowsProgramData, known, &shared));
    }
    found
}

/// Leftovers in `~/.config`, `~/.cache` and `~/.local/share`.
pub fn linux_leftovers(home: &Path, known: &KnownApps) -> Vec<Leftover> {
    if known.len() < MIN_KNOWN {
        return Vec::new();
    }
    let shared = |name: &str| is_shared_linux(name);
    [
        (".config", Place::LinuxConfig),
        (".cache", Place::LinuxCache),
        (".local/share", Place::LinuxData),
    ]
    .into_iter()
    .flat_map(|(dir, place)| leftovers_in(&home.join(dir), place, known, &shared))
    .collect()
}

/// What a `.desktop` launcher says about its app: file name, Name, Exec, StartupWMClass, Icon.
pub fn launcher_names(text: &str, file_stem: &str) -> Vec<String> {
    let mut names = vec![file_stem.to_string()];
    if apps::looks_like_bundle_id(file_stem) {
        names.push(apps::friendly_name(file_stem));
    }
    for line in text
        .lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
    {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" | "StartupWMClass" | "Icon" => names.push(value.to_string()),
            "Exec" => {
                if let Some(program) = exec_program(value) {
                    names.push(program.rsplit('/').next().unwrap_or(program).to_string());
                    names.extend(program_folders(program));
                }
            }
            _ => {}
        }
    }
    names
}

/// The program an `Exec=` line runs, past `env` and its `NAME=value` settings.
fn exec_program(exec: &str) -> Option<&str> {
    exec.split_whitespace()
        .map(|word| word.trim_matches(|c| c == '"' || c == '\''))
        .find(|word| *word != "env" && !word.contains('=') && !word.is_empty())
}

/// Folders of the system's own layout, which name no app.
const SYSTEM_FOLDERS: &[&str] = &[
    "",
    "usr",
    "local",
    "bin",
    "sbin",
    "lib",
    "lib64",
    "libexec",
    "share",
    "opt",
    "home",
    "snap",
    "var",
    "app",
    "apps",
    "applications",
    "programs",
];

/// The folders an app's program sits in, which are often named after the app or its maker:
/// `/opt/brave.com/brave/brave` gives "brave.com" and "brave".
fn program_folders(program: &str) -> Vec<String> {
    let path = Path::new(program);
    if !path.is_absolute() {
        return Vec::new();
    }
    let folders: Vec<String> = path
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let in_opt = folders.get(1).is_some_and(|f| f == "opt");
    let wanted: Vec<String> = if in_opt {
        folders.into_iter().skip(2).collect()
    } else {
        folders.into_iter().last().into_iter().collect()
    };
    wanted
        .into_iter()
        .filter(|f| !SYSTEM_FOLDERS.contains(&f.to_lowercase().as_str()))
        .collect()
}

/// Folders where people keep programs of their own, outside the system's: Go, Bun, Cargo,
/// Deno, Volta, npm, Homebrew and pipx put them here.
fn user_program_dirs(home: &Path, root: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".local/bin"),
        home.join("bin"),
        home.join("go/bin"),
        home.join(".bun/bin"),
        home.join(".cargo/bin"),
        home.join(".deno/bin"),
        home.join(".volta/bin"),
        home.join(".npm-global/bin"),
        home.join(".linuxbrew/bin"),
        root.join("home/linuxbrew/.linuxbrew/bin"),
        root.join("home/linuxbrew/.linuxbrew/opt"),
    ]
}

/// The name of an AppImage without its version and machine: "LM-Studio-0.3.5-x64.AppImage"
/// gives "LM-Studio".
pub(crate) fn appimage_name(file_name: &str) -> Option<String> {
    let lower = file_name.to_lowercase();
    let stem = file_name.get(..lower.strip_suffix(".appimage")?.len())?;
    let words: Vec<&str> = stem
        .split(['-', '_', ' ', '.'])
        .take_while(|w| {
            let w = w.to_lowercase();
            !w.starts_with(|c: char| c.is_ascii_digit())
                && !["x86", "x64", "amd64", "arm64", "aarch64", "linux", "v"].contains(&w.as_str())
        })
        .collect();
    let name = words.join("-");
    (!name.is_empty()).then_some(name)
}

/// AppImages kept in the usual folders, by their names.
fn appimage_names(home: &Path) -> Vec<String> {
    [home.join("Applications"), home.join("Downloads")]
        .iter()
        .flat_map(|dir| fsutil::children(dir))
        .filter_map(|path| appimage_name(&fsutil::file_name(&path)))
        .collect()
}

/// The folders under `/opt` that a launcher's program really sits in, when it is started
/// through a link like `/usr/bin/brave-browser-stable`.
fn linked_program_folders(root: &Path, launcher_text: &str) -> Vec<String> {
    let Some(program) = launcher_text
        .lines()
        .find_map(|l| l.trim().strip_prefix("Exec="))
        .and_then(exec_program)
        .filter(|p| p.starts_with('/'))
    else {
        return Vec::new();
    };
    let opt = fsutil::real_path(&root.join("opt"));
    let real = fsutil::real_path(&root.join(program.trim_start_matches('/')));
    let Ok(rest) = real.strip_prefix(&opt) else {
        return Vec::new();
    };
    rest.parent()
        .into_iter()
        .flat_map(Path::components)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect()
}

/// Everything installed on a Linux system under `root` ("/" outside tests): launchers,
/// Flatpak and Snap apps, programs, and the folders packages put in /usr and /opt.
pub fn linux_known_apps(home: &Path, root: &Path, installed: &InstalledApps) -> KnownApps {
    let mut known = KnownApps::default();
    known.extend_from(installed);
    for dir in [
        root.join("usr/share/applications"),
        root.join("usr/local/share/applications"),
        root.join("var/lib/flatpak/exports/share/applications"),
        root.join("var/lib/snapd/desktop/applications"),
        home.join(".local/share/applications"),
        home.join(".local/share/flatpak/exports/share/applications"),
    ] {
        for launcher in fsutil::children(&dir) {
            if fsutil::extension(&launcher) != "desktop" {
                continue;
            }
            let stem = launcher
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let text = std::fs::read_to_string(&launcher).unwrap_or_default();
            for name in launcher_names(&text, &stem) {
                known.add(&name);
            }
            for name in linked_program_folders(root, &text) {
                known.add(&name);
            }
        }
    }
    for name in appimage_names(home) {
        known.add(&name);
    }
    let folder_lists = [
        root.join("var/lib/flatpak/app"),
        home.join(".local/share/flatpak/app"),
        root.join("snap"),
        root.join("opt"),
        root.join("usr/share"),
        root.join("usr/lib"),
        root.join("usr/local/share"),
        root.join("usr/local/lib"),
        root.join("usr/bin"),
        root.join("usr/local/bin"),
        root.join("usr/sbin"),
    ];
    // Apps in /opt often sit in their maker's folder: /opt/brave.com/brave.
    for vendor in fsutil::children(&root.join("opt")) {
        for app in fsutil::children(&vendor) {
            if fsutil::is_real_dir(&app) {
                known.add(&fsutil::file_name(&app));
            }
        }
    }
    for dir in folder_lists
        .into_iter()
        .chain(user_program_dirs(home, root))
    {
        for entry in fsutil::children(&dir) {
            let name = fsutil::file_name(&entry);
            known.add(&name);
            if apps::looks_like_bundle_id(&name) {
                known.add(&apps::friendly_name(&name));
            }
        }
    }
    known
}

/// Leftovers of removed apps for this system. Empty on macOS. `system_wide` adds folders
/// shared by all users (read-only); it is off when a test passes its own home folder.
pub fn find(home: &Path, installed: &InstalledApps, system_wide: bool) -> Vec<Leftover> {
    platform::find(home, installed, system_wide)
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    pub fn find(_home: &Path, _installed: &InstalledApps, _system_wide: bool) -> Vec<Leftover> {
        Vec::new()
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use crate::winreg::{Key, Root, View};

    const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

    pub fn find(home: &Path, installed: &InstalledApps, system_wide: bool) -> Vec<Leftover> {
        let known = known_apps(installed);
        let program_data = system_wide
            .then(|| std::env::var_os("ProgramData").map(PathBuf::from))
            .flatten();
        windows_leftovers(home, program_data.as_deref(), &known)
    }

    /// Program Files folders (already in `installed`) and every program in the Uninstall keys.
    fn known_apps(installed: &InstalledApps) -> KnownApps {
        let mut known = KnownApps::default();
        known.extend_from(installed);
        for (root, view) in [
            (Root::LocalMachine, View::Bits64),
            (Root::LocalMachine, View::Bits32),
            (Root::CurrentUser, View::Default),
        ] {
            let Some(uninstall) = Key::open(root, UNINSTALL, view) else {
                continue;
            };
            for id in uninstall.subkeys() {
                if !id.starts_with('{') {
                    known.add(&id);
                }
                if let Some(program) = Key::open(root, &format!(r"{UNINSTALL}\{id}"), view) {
                    add_program(&mut known, &program);
                }
            }
        }
        known
    }

    fn add_program(known: &mut KnownApps, program: &Key) {
        for field in ["DisplayName", "Publisher"] {
            if let Some(text) = program.text(field) {
                known.add(&text);
            }
        }
        // The folder it is installed in, and its parent ("Vendor\App").
        if let Some(location) = program.text("InstallLocation") {
            let path = PathBuf::from(location.trim().trim_matches('"'));
            for part in path.components().rev().take(2) {
                known.add(&part.as_os_str().to_string_lossy());
            }
        }
        if let Some(icon) = program.text("DisplayIcon") {
            let file = icon.split(',').next().unwrap_or_default().trim_matches('"');
            if let Some(stem) = Path::new(file).file_stem() {
                known.add(&stem.to_string_lossy());
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    use super::*;

    pub fn find(home: &Path, installed: &InstalledApps, _system_wide: bool) -> Vec<Leftover> {
        let known = linux_known_apps(home, Path::new("/"), installed);
        linux_leftovers(home, &known)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(names: &[&str]) -> KnownApps {
        let mut k = KnownApps::default();
        for n in names {
            k.add(n);
        }
        k
    }

    #[test]
    fn loose_matching_keeps_anything_close_to_an_installed_name() {
        let k = known(&[
            "Microsoft Visual Studio Code",
            "Slack (Machine - MSI)",
            "JetBrains s.r.o.",
        ]);
        assert!(k.matches("Code"));
        assert!(k.matches("slack"));
        assert!(k.matches("JetBrains"));
        assert!(k.matches("org.example.slack"));
        assert!(k.matches("ab"), "too short to judge");
        assert!(k.matches("1234"), "no letters");
        assert!(!k.matches("OldGame"));
    }

    #[test]
    fn launcher_names_cover_name_program_and_id() {
        let text = "[Desktop Entry]\nName=Maps\nExec=/usr/bin/gnome-maps %U\nIcon=org.gnome.Maps\n[Desktop Action new]\nName=Other\n";
        let names = launcher_names(text, "org.gnome.Maps");
        assert!(names.contains(&"Maps".to_string()));
        assert!(names.contains(&"gnome-maps".to_string()));
        assert!(!names.contains(&"Other".to_string()));
    }

    #[test]
    fn launcher_programs_and_appimages_name_their_apps() {
        let text = "[Desktop Entry]\nExec=env A=1 \"/opt/brave.com/brave/brave\" %U\n";
        let names = launcher_names(text, "brave-browser");
        for name in ["brave", "brave.com"] {
            assert!(names.contains(&name.to_string()), "{names:?}");
        }
        assert!(!names.contains(&"opt".to_string()), "{names:?}");
        assert_eq!(program_folders("/usr/bin/foo"), Vec::<String>::new());
        assert_eq!(program_folders("/home/a/Tools/Foo/foo"), vec!["Foo"]);
        assert_eq!(
            appimage_name("LM-Studio-0.3.5-x64.AppImage").as_deref(),
            Some("LM-Studio")
        );
        assert_eq!(
            appimage_name("Cursor-0.42.3x86_64.AppImage").as_deref(),
            Some("Cursor")
        );
        assert_eq!(appimage_name("notes.txt"), None);
    }

    #[test]
    fn vendor_folders_belong_to_their_apps() {
        let k = known(&["Brave Web Browser", "Unity Hub"]);
        assert!(k.matches("BraveSoftware"));
        assert!(k.matches("unity3d"));
        assert!(!known(&["Firefox"]).matches("BraveSoftware"));
    }

    #[test]
    fn names_say_where_the_leftover_is() {
        let l = Leftover {
            path: PathBuf::from("/h/.cache/foo"),
            app: "Foo".into(),
            place: Place::LinuxCache,
        };
        assert_eq!(l.display_name(Lang::Pt), "Restos de Foo (cache)");
        assert_eq!(l.display_name(Lang::En), "Leftovers of Foo (cache)");
        assert_eq!(l.display_name(Lang::Es), "Restos de Foo (caché)");
    }

    #[test]
    fn nothing_is_offered_when_the_installed_list_is_empty() {
        let dir = std::env::temp_dir().join(format!("allclean-orph-empty-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".config/oldtool")).unwrap();
        assert!(linux_leftovers(&dir, &known(&["a"])).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
