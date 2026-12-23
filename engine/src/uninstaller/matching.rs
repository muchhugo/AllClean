//! Finds the files an app keeps in the user's Library and home folder, the way uninstallers
//! like AppCleaner or Revo do: first by its bundle id, then by its name ("Minecraft Launcher"
//! keeps its game in `Application Support/minecraft`).
//!
//! Pure path and name logic, so it builds and is tested on every system. Precision comes
//! before reach: a name has to equal one of the app's keys exactly, and a file that more than
//! one installed app could own is never offered with any of them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::apps::normalize;
use crate::fsutil;
use crate::guard;
use crate::model::{LeftoverKind, MatchKind};
use crate::scanner::APP_CACHE_FOLDERS;

/// What an installed app is called, which is all the matching needs to know about it.
#[derive(Clone, Debug, Default)]
pub(crate) struct AppIdentity {
    /// The name the app shows, from its Info.plist.
    pub name: String,
    /// The bundle's file name without ".app".
    pub file_stem: String,
    pub bundle_id: String,
    /// The program inside the bundle (`CFBundleExecutable`), which names its crash reports.
    pub executable: String,
    /// The team that signs the app, like `UBF8T346G9`, when it is known.
    pub team_id: Option<String>,
}

/// A file or folder that belongs to an app, and how it was tied to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub path: PathBuf,
    pub matched_by: MatchKind,
}

/// Shorter names are too likely to be someone else's.
const MIN_KEY_LEN: usize = 4;

/// Words an app's name often ends with but its folders don't: "Minecraft Launcher" keeps
/// `minecraft`, "Foo Desktop" keeps `Foo`. Release channels are here too, so "Firefox
/// Developer Edition" and "Firefox Nightly" also claim `Firefox`, the folder all of them
/// share, and none of them is offered it while another one is installed.
const TRAILING_WORDS: &[&str] = &[
    "launcher",
    "app",
    "desktop",
    "helper",
    "mac",
    "macos",
    "osx",
    "beta",
    "lite",
    "client",
    "updater",
    "developer",
    "edition",
    "nightly",
    "esr",
    "canary",
    "insiders",
    "preview",
    "dev",
];

/// The trailing words that can be cut from a bundle id part written as one word
/// ("minecraftlauncher"). Short ones are left out, since "whatsapp" is not "whats" + "app".
const ID_TRAILING_WORDS: &[&str] = &["launcher", "desktop", "helper", "client", "updater"];

/// Vendor folders that hold several apps' data. Never offered on a name match.
const SHARED_NAMES: &[&str] = &[
    "apple",
    "google",
    "microsoft",
    "adobe",
    "jetbrains",
    "mozilla",
    "oracle",
    "java",
    "electron",
    "unity",
    "unitytechnologies",
    "github",
    "autodesk",
    "blizzard",
    "valve",
    "mojang",
    "logitech",
    "intel",
    "nvidia",
];

/// Words that name a kind of thing rather than an app.
const GENERIC_NAMES: &[&str] = &[
    "application",
    "applications",
    "assistant",
    "backup",
    "backups",
    "browser",
    "cache",
    "caches",
    "calendar",
    "chat",
    "chromium",
    "cloud",
    "code",
    "common",
    "config",
    "configuration",
    "cookies",
    "crashpad",
    "crashreporter",
    "daemon",
    "data",
    "default",
    "documents",
    "downloads",
    "drive",
    "editor",
    "extensions",
    "files",
    "game",
    "games",
    "home",
    "install",
    "installer",
    "library",
    "local",
    "login",
    "logs",
    "mail",
    "manager",
    "media",
    "messages",
    "music",
    "network",
    "notes",
    "photos",
    "player",
    "plugin",
    "plugins",
    "preferences",
    "server",
    "service",
    "services",
    "settings",
    "setup",
    "shared",
    "sparkle",
    "squirrel",
    "storage",
    "studio",
    "support",
    "sync",
    "system",
    "temp",
    "terminal",
    "tools",
    "uninstall",
    "update",
    "updates",
    "user",
    "users",
    "utilities",
    "utility",
    "video",
    "videos",
    "viewer",
    "webkit",
];

/// Home folders that hold keys, credentials or tools many programs share, or the settings,
/// logins and models of a command line tool that has an app with the same name (Claude Code
/// keeps `~/.claude`, Codex keeps its login in `~/.codex`). Never offered, even when an app
/// has the same name.
const PROTECTED_DOT_FOLDERS: &[&str] = &[
    "android", "aws", "azure", "bun", "cache", "cargo", "claude", "codex", "conda", "config",
    "copilot", "deno", "docker", "dotnet", "gem", "gemini", "git", "gnupg", "gradle", "kube",
    "local", "m2", "npm", "nvm", "ollama", "pnpm", "pyenv", "rbenv", "rustup", "ssh", "trash",
    "vim", "volta", "vscode", "yarn",
];

/// Library folders searched for a folder or file named like the app.
const NAME_FOLDERS: &[&str] = &["Application Support", "Caches", "Logs"];

/// The names an app's folders can have: its name, its file name and the last part of its
/// bundle id, each also without a trailing word like "Launcher". Normalized, at least
/// [`MIN_KEY_LEN`] long, and never a vendor or a generic word.
pub(crate) fn name_keys(app: &AppIdentity) -> Vec<String> {
    let mut keys = Vec::new();
    push_keys(&words(&app.name), &mut keys);
    push_keys(&words(&app.file_stem), &mut keys);
    if let Some(last) = app.bundle_id.rsplit('.').next() {
        push_keys(&words(last), &mut keys);
        let joined = normalize(last);
        keys.extend(
            ID_TRAILING_WORDS
                .iter()
                .filter_map(|word| joined.strip_suffix(word))
                .map(str::to_owned),
        );
    }
    let mut seen = HashSet::new();
    keys.into_iter()
        .filter(|key| is_usable_key(key))
        .filter(|key| seen.insert(key.clone()))
        .collect()
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// All the words joined, then again without each trailing word in [`TRAILING_WORDS`].
fn push_keys(words: &[String], out: &mut Vec<String>) {
    let mut end = words.len();
    while end > 0 {
        out.push(words[..end].concat());
        if !TRAILING_WORDS.contains(&words[end - 1].as_str()) {
            break;
        }
        end -= 1;
    }
}

pub(crate) fn is_usable_key(key: &str) -> bool {
    key.chars().count() >= MIN_KEY_LEN
        && key.chars().any(char::is_alphabetic)
        && !SHARED_NAMES.contains(&key)
        && !GENERIC_NAMES.contains(&key)
        && !TRAILING_WORDS.contains(&key)
}

/// Each app's leftovers, in the order of `apps`. Something more than one app could own
/// (the same path, or one inside the other) is left out for all of them: two copies of an
/// app, or two apps with the same name, share it.
///
/// Every app on the disk belongs in `apps`, even the ones that are not listed, like Apple's,
/// so their files count as taken. `tools` names the command line tools on the disk: a
/// dot-folder named like one of them is the tool's, not the app's, and is never offered.
pub(crate) fn find_leftovers(
    home: &Path,
    apps: &[AppIdentity],
    tools: &HashSet<String>,
) -> Vec<Vec<Candidate>> {
    let index = HomeIndex::read(home, tools);
    // A team's shared folders are offered only with the one app it signs: with two, they
    // could be either's.
    let mut teams: HashMap<String, usize> = HashMap::new();
    for team in apps.iter().filter_map(|app| app.team_id.as_deref()) {
        *teams.entry(team.to_lowercase()).or_default() += 1;
    }
    let found: Vec<Vec<Candidate>> = apps
        .iter()
        .map(|app| {
            let team_is_its_own = app
                .team_id
                .as_deref()
                .is_some_and(|team| teams.get(&team.to_lowercase()) == Some(&1));
            index.candidates(app, team_is_its_own)
        })
        .collect();

    // Who claims each path, and who claims something inside it.
    let mut owners: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut owners_below: HashMap<String, HashSet<usize>> = HashMap::new();
    for (app, list) in found.iter().enumerate() {
        for candidate in list {
            owners
                .entry(claim_key(&candidate.path))
                .or_default()
                .insert(app);
            for parent in ancestors_below(home, &candidate.path) {
                owners_below
                    .entry(claim_key(parent))
                    .or_default()
                    .insert(app);
            }
        }
    }
    let someone_else = |map: &HashMap<String, HashSet<usize>>, path: &Path, app: usize| {
        map.get(&claim_key(path))
            .is_some_and(|apps| apps.iter().any(|&other| other != app))
    };

    found
        .into_iter()
        .enumerate()
        .map(|(app, list)| {
            list.into_iter()
                .filter(|c| {
                    !someone_else(&owners, &c.path, app)
                        && !someone_else(&owners_below, &c.path, app)
                        && !ancestors_below(home, &c.path).any(|p| someone_else(&owners, p, app))
                })
                .collect()
        })
        .collect()
}

/// The folders between `path` and `home`, both left out.
fn ancestors_below<'a>(home: &'a Path, path: &'a Path) -> impl Iterator<Item = &'a Path> {
    path.ancestors()
        .skip(1)
        .take_while(move |p| *p != home && p.starts_with(home))
}

/// The Mac's disk ignores case, so two spellings of one path are one claim.
fn claim_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Only something inside a Library folder (never the folder itself) or a dot-folder in the
/// home folder is ever offered, and never a place that holds keys, mail or browser profiles.
fn is_offerable(home: &Path, path: &Path) -> bool {
    if guard::is_always_kept(home, path) {
        return false;
    }
    if let Ok(rest) = path.strip_prefix(home.join("Library")) {
        return rest.components().count() >= 2;
    }
    let name = fsutil::file_name(path);
    path.parent() == Some(home)
        && name
            .strip_prefix('.')
            .is_some_and(|rest| !rest.is_empty() && !PROTECTED_DOT_FOLDERS.contains(&rest))
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// The home folder's Library listed once, so each app's lookups are cheap.
struct HomeIndex {
    home: PathBuf,
    lib: PathBuf,
    /// What [`NAME_FOLDERS`] hold, by normalized name.
    by_name: HashMap<String, Vec<PathBuf>>,
    /// Preference files named like an app rather than an id ("Minecraft.plist").
    plain_preferences: HashMap<String, Vec<PathBuf>>,
    /// Folders like `~/.minecraft`, by the lowercase name after the dot. Folders named like
    /// a command line tool are left out.
    dot_folders: HashMap<String, PathBuf>,
    group_containers: Vec<PathBuf>,
    launch_agents: Vec<PathBuf>,
    by_host: Vec<PathBuf>,
    containers: Vec<PathBuf>,
    app_scripts: Vec<PathBuf>,
    preferences: Vec<PathBuf>,
    /// Crash, hang and spin reports in `Logs/DiagnosticReports`.
    crash_reports: Vec<PathBuf>,
}

impl HomeIndex {
    fn read(home: &Path, tools: &HashSet<String>) -> HomeIndex {
        let lib = home.join("Library");
        let mut by_name: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for folder in NAME_FOLDERS {
            for path in fsutil::children(&lib.join(folder)) {
                by_name
                    .entry(normalize(&fsutil::file_name(&path)))
                    .or_default()
                    .push(path);
            }
        }
        let preferences = fsutil::children(&lib.join("Preferences"));
        let mut plain_preferences: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for path in &preferences {
            let name = fsutil::file_name(path);
            if let Some(stem) = name.strip_suffix(".plist").filter(|s| !s.contains('.')) {
                plain_preferences
                    .entry(normalize(stem))
                    .or_default()
                    .push(path.clone());
            }
        }
        let tools: HashSet<String> = tools.iter().map(|t| normalize(t)).collect();
        let dot_folders = fsutil::children(home)
            .into_iter()
            .filter(|p| fsutil::is_real_dir(p))
            .filter_map(|path| {
                let rest = fsutil::file_name(&path).strip_prefix('.')?.to_lowercase();
                let plain = !rest.is_empty() && rest.chars().all(char::is_alphanumeric);
                (plain && !tools.contains(&rest)).then_some((rest, path))
            })
            .collect();
        HomeIndex {
            group_containers: fsutil::children(&lib.join("Group Containers")),
            launch_agents: fsutil::children(&lib.join("LaunchAgents")),
            by_host: fsutil::children(&lib.join("Preferences/ByHost")),
            containers: fsutil::children(&lib.join("Containers")),
            app_scripts: fsutil::children(&lib.join("Application Scripts")),
            crash_reports: fsutil::children(&lib.join("Logs/DiagnosticReports"))
                .into_iter()
                .filter(|p| is_crash_report_name(&fsutil::file_name(p)))
                .collect(),
            preferences,
            home: home.to_path_buf(),
            lib,
            by_name,
            plain_preferences,
            dot_folders,
        }
    }

    /// Everything the app could own, before checking whether another app could own it too.
    /// `team_is_its_own` says no other installed app is signed by the app's team.
    fn candidates(&self, app: &AppIdentity, team_is_its_own: bool) -> Vec<Candidate> {
        let mut found = Vec::new();
        let tagged = |paths: Vec<PathBuf>, matched_by: MatchKind| {
            paths
                .into_iter()
                .map(move |path| Candidate { path, matched_by })
        };
        found.extend(tagged(
            self.by_id(&app.bundle_id, app.team_id.as_deref()),
            MatchKind::BundleId,
        ));
        found.extend(tagged(self.crash_reports_of(app), MatchKind::BundleId));
        found.extend(tagged(self.by_name(app), MatchKind::Name));
        if team_is_its_own {
            found.extend(tagged(
                self.by_team(app.team_id.as_deref()),
                MatchKind::Team,
            ));
        }

        let mut seen = HashSet::new();
        let found: Vec<Candidate> = found
            .into_iter()
            .filter(|c| fsutil::exists(&c.path) && !is_link(&c.path))
            .filter(|c| is_offerable(&self.home, &c.path))
            .filter(|c| seen.insert(claim_key(&c.path)))
            .collect();
        // A folder inside another one already offered is counted with it.
        let claimed: HashSet<String> = found.iter().map(|c| claim_key(&c.path)).collect();
        found
            .into_iter()
            .filter(|c| {
                !ancestors_below(&self.home, &c.path).any(|p| claimed.contains(&claim_key(p)))
            })
            .collect()
    }

    /// Files named after the bundle id, in the places macOS gives each app.
    fn by_id(&self, id: &str, team: Option<&str>) -> Vec<PathBuf> {
        if id.is_empty() {
            return Vec::new();
        }
        let lib = &self.lib;
        let mut paths = vec![
            lib.join("Application Support").join(id),
            lib.join("Caches").join(id),
            // Where Electron apps download their updates.
            lib.join("Caches").join(format!("{id}.ShipIt")),
            lib.join("Containers").join(id),
            lib.join("Application Scripts").join(id),
            lib.join("HTTPStorages").join(id),
            lib.join("HTTPStorages").join(format!("{id}.binarycookies")),
            lib.join("WebKit").join(id),
            lib.join("Logs").join(id),
            lib.join("Cookies").join(format!("{id}.binarycookies")),
            lib.join("Preferences").join(format!("{id}.plist")),
            lib.join("Saved Application State")
                .join(format!("{id}.savedState")),
        ];
        let lower = id.to_lowercase();
        // ByHost files are "<id>.<host id>.plist", launch agents "<id>.plist" or
        // "<id>.<helper>.plist". A longer id ("<id>.beta.x") is another app's.
        let one_more_part = |path: &Path| {
            fsutil::file_name(path)
                .to_lowercase()
                .strip_prefix(&format!("{lower}."))
                .and_then(|rest| rest.strip_suffix(".plist").map(str::to_owned))
                .is_some_and(|part| !part.is_empty() && !part.contains('.'))
        };
        paths.extend(self.by_host.iter().filter(|p| one_more_part(p)).cloned());
        paths.extend(
            self.launch_agents
                .iter()
                .filter(|p| {
                    one_more_part(p)
                        || fsutil::file_name(p).to_lowercase() == format!("{lower}.plist")
                })
                .cloned(),
        );
        // Its extensions' containers and scripts are "<id>.<extension>", and its preference
        // files "<id>.<part>.plist". A longer id ("<id>.beta") may be another app's: when
        // that app is installed, it claims the same file and neither gets it.
        let extended = |path: &&PathBuf| {
            fsutil::file_name(path)
                .to_lowercase()
                .strip_prefix(&format!("{lower}."))
                .is_some_and(|rest| !rest.is_empty())
        };
        paths.extend(self.containers.iter().filter(extended).cloned());
        paths.extend(self.app_scripts.iter().filter(extended).cloned());
        paths.extend(
            self.preferences
                .iter()
                .filter(extended)
                .filter(|p| {
                    fsutil::file_name(p)
                        .to_lowercase()
                        .strip_prefix(&format!("{lower}."))
                        .and_then(|rest| rest.strip_suffix(".plist"))
                        .is_some_and(|part| !part.is_empty())
                })
                .cloned(),
        );
        if let Some(team) = team {
            let name = format!("{}.{lower}", team.to_lowercase());
            paths.extend(
                self.app_scripts
                    .iter()
                    .filter(|p| fsutil::file_name(p).to_lowercase() == name)
                    .cloned(),
            );
        }
        // Group containers are "<team id>.<id>" or "group.<id>".
        paths.extend(
            self.group_containers
                .iter()
                .filter(|p| {
                    let name = fsutil::file_name(p).to_lowercase();
                    name == lower
                        || name
                            .strip_suffix(&format!(".{lower}"))
                            .is_some_and(|prefix| !prefix.is_empty() && !prefix.contains('.'))
                })
                .cloned(),
        );
        paths
    }

    /// The group containers of the app's team, like `<team id>.shared`. Only called when no
    /// other installed app has that team.
    fn by_team(&self, team: Option<&str>) -> Vec<PathBuf> {
        let Some(team) = team.filter(|t| crate::uninstaller::runner::is_team_id(t)) else {
            return Vec::new();
        };
        let prefix = format!("{}.", team.to_lowercase());
        self.group_containers
            .iter()
            .filter(|p| {
                fsutil::file_name(p)
                    .to_lowercase()
                    .strip_prefix(&prefix)
                    .is_some_and(|rest| !rest.is_empty())
            })
            .cloned()
            .collect()
    }

    /// The crash reports of the app: named after its program or its name, like
    /// `Slack_2026-01-02-030405_Mac.crash` or `Slack-2026-01-02-030405.ips`, and naming its
    /// bundle id inside, so another app's program with the same name is never taken.
    fn crash_reports_of(&self, app: &AppIdentity) -> Vec<PathBuf> {
        if app.bundle_id.is_empty() {
            return Vec::new();
        }
        let names: Vec<String> = [&app.executable, &app.name, &app.file_stem]
            .into_iter()
            .map(|n| n.trim().to_lowercase())
            .filter(|n| !n.is_empty())
            .collect();
        self.crash_reports
            .iter()
            .filter(|p| {
                let file = fsutil::file_name(p).to_lowercase();
                names.iter().any(|name| is_report_of(&file, name))
            })
            .filter(|p| fsutil::is_regular_file(p))
            .filter(|p| report_names_bundle(p, &app.bundle_id))
            .cloned()
            .collect()
    }

    /// Folders and files named like the app, in the Library and as dot-folders at home.
    fn by_name(&self, app: &AppIdentity) -> Vec<PathBuf> {
        let keys = name_keys(app);
        let mut paths = Vec::new();
        for key in &keys {
            paths.extend(self.by_name.get(key).into_iter().flatten().cloned());
            paths.extend(
                self.plain_preferences
                    .get(key)
                    .into_iter()
                    .flatten()
                    .cloned(),
            );
            paths.extend(self.dot_folders.get(key).cloned());
        }
        // A vendor folder holding the app's own one: "Blackmagic Design/DaVinci Resolve" for
        // "com.blackmagic-design.DaVinciResolve". Only the app's folder, never the vendor's.
        let vendor = app
            .bundle_id
            .split('.')
            .nth(1)
            .map(normalize)
            .unwrap_or_default();
        if vendor.len() >= 2 {
            for vendor_dir in self.by_name.get(&vendor).into_iter().flatten() {
                if !fsutil::is_real_dir(vendor_dir) {
                    continue;
                }
                paths.extend(
                    fsutil::children(vendor_dir)
                        .into_iter()
                        .filter(|p| keys.contains(&normalize(&fsutil::file_name(p)))),
                );
            }
        }
        paths
    }
}

/// The kinds of files the system writes when a program crashes, hangs or spins.
fn is_crash_report_name(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or_default().to_lowercase();
    name.contains('.') && matches!(ext.as_str(), "ips" | "crash" | "diag" | "hang" | "spin")
}

/// `file` (lowercase) is `<name>_<digit>…` or `<name>-<digit>…`: a report of the program
/// called `name`, followed by the date it was written.
fn is_report_of(file: &str, name: &str) -> bool {
    file.strip_prefix(name).is_some_and(|rest| {
        let mut chars = rest.chars();
        matches!(chars.next(), Some('_' | '-')) && chars.next().is_some_and(|c| c.is_ascii_digit())
    })
}

/// The report says it is about the app with bundle id `id`: in the JSON header of an `.ips`
/// file (`"bundleID"`), or on an `Identifier:` line of an older report.
fn report_names_bundle(path: &Path, id: &str) -> bool {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = Vec::new();
    if file.take(64 * 1024).read_to_end(&mut head).is_err() {
        return false;
    }
    let text = String::from_utf8_lossy(&head);
    let header: Option<serde_json::Value> = text
        .lines()
        .next()
        .and_then(|line| serde_json::from_str(line).ok());
    let in_header = header
        .as_ref()
        .and_then(|h| h.get("bundleID"))
        .and_then(|v| v.as_str())
        .is_some_and(|b| b.eq_ignore_ascii_case(id));
    in_header
        || text.lines().any(|line| {
            line.strip_prefix("Identifier:")
                .is_some_and(|value| value.trim().eq_ignore_ascii_case(id))
        })
}

/// True when the home folder's Library holds group containers or scripts named after a team
/// id, the only places a team id is needed for. Reading it costs a call to codesign per app.
pub(crate) fn has_team_named_items(home: &Path) -> bool {
    let lib = home.join("Library");
    ["Group Containers", "Application Scripts"]
        .iter()
        .flat_map(|folder| fsutil::children(&lib.join(folder)))
        .any(|p| {
            fsutil::file_name(&p)
                .split('.')
                .next()
                .is_some_and(crate::uninstaller::runner::is_team_id)
        })
}

/// Sorts a leftover by the Library folder it sits in. Anything else, like a dot-folder at
/// home, is the app's data.
pub(crate) fn kind_of(lib: &Path, path: &Path) -> LeftoverKind {
    let first = path
        .strip_prefix(lib)
        .ok()
        .and_then(|rest| rest.components().next())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .unwrap_or_default();
    match first.as_str() {
        "Caches" | "Saved Application State" => LeftoverKind::Cache,
        "Logs" => LeftoverKind::Logs,
        "Preferences" => LeftoverKind::Settings,
        _ => LeftoverKind::Data,
    }
}

/// The caches among an app's leftovers, and the ones inside its data folders: the Chromium
/// cache folders in Application Support and the Caches folder of its container. Each keeps
/// the match of the leftover it was found in.
pub(crate) fn cache_paths(lib: &Path, leftovers: &[Candidate]) -> Vec<Candidate> {
    let mut caches = Vec::new();
    for leftover in leftovers {
        let path = &leftover.path;
        let inner: Vec<PathBuf> = match kind_of(lib, path) {
            LeftoverKind::Cache => vec![path.clone()],
            LeftoverKind::Data if path.starts_with(lib.join("Application Support")) => {
                APP_CACHE_FOLDERS
                    .iter()
                    .map(|folder| path.join(folder))
                    .filter(|p| fsutil::is_real_dir(p))
                    .collect()
            }
            LeftoverKind::Data if path.starts_with(lib.join("Containers")) => {
                let inner = path.join("Data/Library/Caches");
                if fsutil::is_real_dir(&inner) {
                    vec![inner]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        };
        caches.extend(inner.into_iter().map(|path| Candidate {
            path,
            matched_by: leftover.matched_by,
        }));
    }
    caches
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn sandbox(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("allclean-uninstall-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"data").unwrap();
    }

    fn app(name: &str, stem: &str, id: &str) -> AppIdentity {
        AppIdentity {
            name: name.into(),
            file_stem: stem.into(),
            bundle_id: id.into(),
            ..AppIdentity::default()
        }
    }

    fn minecraft() -> AppIdentity {
        app(
            "Minecraft Launcher",
            "Minecraft",
            "com.mojang.minecraftlauncher",
        )
    }

    /// Each app's leftovers as paths under the home folder, with how they matched.
    fn found(home: &Path, apps: &[AppIdentity]) -> Vec<Vec<(String, MatchKind)>> {
        found_with_tools(home, apps, &[])
    }

    fn found_with_tools(
        home: &Path,
        apps: &[AppIdentity],
        tools: &[&str],
    ) -> Vec<Vec<(String, MatchKind)>> {
        let tools: HashSet<String> = tools.iter().map(|t| t.to_string()).collect();
        find_leftovers(home, apps, &tools)
            .into_iter()
            .map(|list| {
                list.into_iter()
                    .map(|c| {
                        let rest = c.path.strip_prefix(home).unwrap();
                        let rest = rest
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy().into_owned())
                            .collect::<Vec<_>>()
                            .join("/");
                        (rest, c.matched_by)
                    })
                    .collect()
            })
            .collect()
    }

    fn paths(list: &[(String, MatchKind)]) -> Vec<&str> {
        list.iter().map(|(p, _)| p.as_str()).collect()
    }

    #[test]
    fn keys_cover_the_name_the_file_and_the_id_without_trailing_words() {
        let keys = name_keys(&minecraft());
        assert!(keys.contains(&"minecraftlauncher".to_string()), "{keys:?}");
        assert!(keys.contains(&"minecraft".to_string()), "{keys:?}");

        let keys = name_keys(&app("Foo Desktop Beta", "Foo Desktop Beta", "com.acme.foo"));
        assert_eq!(keys, vec!["foodesktopbeta", "foodesktop"], "{keys:?}");

        // Short, vendor and generic names are never keys, and "whatsapp" is one word.
        assert!(name_keys(&app("Box", "Box", "com.box.box")).is_empty());
        assert!(name_keys(&app("Google", "Google", "com.google.google")).is_empty());
        assert!(name_keys(&app("Helper", "Helper", "com.acme.studio")).is_empty());
        let keys = name_keys(&app("WhatsApp", "WhatsApp", "net.whatsapp.WhatsApp"));
        assert_eq!(keys, vec!["whatsapp"], "{keys:?}");

        // Release channels share the folder of the app they are a version of.
        for name in [
            "Firefox Developer Edition",
            "Firefox Nightly",
            "Firefox ESR",
            "Firefox Preview",
        ] {
            let keys = name_keys(&app(name, name, "org.mozilla.other"));
            assert!(keys.contains(&"firefox".to_string()), "{name}: {keys:?}");
        }
        let keys = name_keys(&app(
            "Chrome Canary",
            "Chrome Canary",
            "com.google.Chrome.canary",
        ));
        assert!(keys.contains(&"chrome".to_string()), "{keys:?}");
    }

    #[test]
    fn the_minecraft_game_folder_is_found_by_name() {
        let home = sandbox("minecraft");
        let lib = home.join("Library");
        write(&lib.join("Application Support/minecraft/versions/1.21/1.21.jar"));
        write(&lib.join("Application Support/com.mojang.minecraftlauncher/state.json"));
        write(&lib.join("Caches/com.mojang.minecraftlauncher/cache.bin"));
        write(&home.join(".minecraft/options.txt"));
        write(&lib.join("Application Support/Minecraft Education/data.db"));

        let found = found(&home, &[minecraft()]);
        let list = &found[0];
        assert!(list.contains(&(
            "Library/Application Support/minecraft".into(),
            MatchKind::Name
        )));
        assert!(list.contains(&(
            "Library/Application Support/com.mojang.minecraftlauncher".into(),
            MatchKind::BundleId
        )));
        assert!(list.contains(&(
            "Library/Caches/com.mojang.minecraftlauncher".into(),
            MatchKind::BundleId
        )));
        assert!(list.contains(&(".minecraft".into(), MatchKind::Name)));
        assert!(
            !paths(list).iter().any(|p| p.contains("Education")),
            "{list:?}"
        );
        assert_eq!(
            kind_of(&lib, &lib.join("Application Support/minecraft")),
            LeftoverKind::Data
        );
        assert_eq!(kind_of(&lib, &home.join(".minecraft")), LeftoverKind::Data);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn group_containers_and_launch_agents_are_found_by_id() {
        let home = sandbox("groups");
        let lib = home.join("Library");
        for name in [
            "Group Containers/ABCDE12345.com.acme.notepad/db.sqlite",
            "Group Containers/group.com.acme.notepad/db.sqlite",
            "Group Containers/ABCDE12345.com.acme/db.sqlite",
            "Group Containers/x.y.com.acme.notepad/db.sqlite",
            "LaunchAgents/com.acme.notepad.plist",
            "LaunchAgents/com.acme.notepad.helper.plist",
            "LaunchAgents/com.acme.notepad.pro.agent.plist",
            "LaunchAgents/com.acme.notepadpro.plist",
        ] {
            write(&lib.join(name));
        }
        let found = found(&home, &[app("Notepad", "Notepad", "com.acme.notepad")]);
        let mut list = paths(&found[0]);
        list.sort();
        assert_eq!(
            list,
            vec![
                "Library/Group Containers/ABCDE12345.com.acme.notepad",
                "Library/Group Containers/group.com.acme.notepad",
                "Library/LaunchAgents/com.acme.notepad.helper.plist",
                "Library/LaunchAgents/com.acme.notepad.plist",
            ]
        );
        assert!(
            found[0]
                .iter()
                .all(|(_, kind)| *kind == MatchKind::BundleId)
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_vendor_folder_offers_only_the_apps_own_folder() {
        let home = sandbox("vendor");
        let lib = home.join("Library");
        write(&lib.join("Application Support/Blackmagic Design/DaVinci Resolve/prefs.xml"));
        write(&lib.join("Application Support/Blackmagic Design/Fusion/prefs.xml"));
        write(&lib.join("Application Support/Google/Chrome/Default/History"));
        write(&lib.join("Application Support/Google/DriveFS/db"));
        let found = found(
            &home,
            &[
                app(
                    "DaVinci Resolve",
                    "DaVinci Resolve",
                    "com.blackmagic-design.DaVinciResolve",
                ),
                app("Google Chrome", "Google Chrome", "com.google.Chrome"),
            ],
        );
        assert_eq!(
            found[0],
            vec![(
                "Library/Application Support/Blackmagic Design/DaVinci Resolve".to_string(),
                MatchKind::Name
            )]
        );
        assert_eq!(
            paths(&found[1]),
            vec!["Library/Application Support/Google/Chrome"]
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn shared_and_risky_folders_are_never_offered() {
        let home = sandbox("shared");
        let lib = home.join("Library");
        write(&lib.join("Application Support/Adobe/data"));
        write(&lib.join("Application Support/Box/data"));
        write(&lib.join("Application Support/minecraft/data"));
        write(&lib.join("Application Support/Acme/settings"));
        write(&lib.join("Application Support/Acme/Paint/canvas"));
        write(&home.join(".docker/config.json"));
        write(&home.join(".dropbox"));
        let found = found(
            &home,
            &[
                app("Adobe", "Adobe", "com.adobe.adobe"),
                app("Box", "Box", "com.box.box"),
                // Two apps whose keys meet: neither gets the folder.
                minecraft(),
                app("Minecraft", "Minecraft", "com.example.minecraft"),
                // One app's folder holds the other's: neither is offered.
                app("Acme", "Acme", "com.acme.acme"),
                app("Acme Paint", "Acme Paint", "com.acme.paint"),
                // A credentials folder, and a dot-file rather than a folder.
                app("Docker", "Docker", "com.docker.docker"),
                app("Dropbox", "Dropbox", "com.getdropbox.dropbox"),
            ],
        );
        assert!(found.iter().all(Vec::is_empty), "{found:?}");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn the_library_folders_themselves_are_never_offered() {
        let home = sandbox("top");
        write(&home.join("Library/Application Support/x"));
        // An app named after a Library folder, and one named like the home folder itself.
        let found = found(
            &home,
            &[app(
                "Application Support",
                "Application Support",
                "com.acme.support",
            )],
        );
        assert!(found[0].is_empty(), "{found:?}");
        assert!(!is_offerable(&home, &home));
        assert!(!is_offerable(&home, &home.join("Library")));
        assert!(!is_offerable(&home, &home.join("Library/Caches")));
        assert!(!is_offerable(&home, &home.join("Documents")));
        assert!(!is_offerable(&home, &home.join(".ssh")));
        assert!(is_offerable(&home, &home.join("Library/Caches/foo")));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn dot_folders_of_command_line_tools_are_never_offered() {
        let home = sandbox("tools");
        let lib = home.join("Library");
        for folder in [
            ".claude",
            ".codex",
            ".ollama",
            ".vscode",
            ".foobar",
            ".minecraft",
        ] {
            write(&home.join(folder).join("settings.json"));
        }
        write(&lib.join("Application Support/Chat/history.db"));
        let apps = [
            app("Claude", "Claude", "com.anthropic.claudefordesktop"),
            app("Codex", "Codex", "com.openai.codex"),
            app("Ollama", "Ollama", "com.electron.ollama"),
            app(
                "Visual Studio Code",
                "Visual Studio Code",
                "com.microsoft.VSCode",
            ),
            app("Foobar", "Foobar", "com.acme.foobar"),
            app("Chat", "Chat", "com.acme.chat"),
            minecraft(),
        ];
        let with_tools = found_with_tools(&home, &apps, &["foobar", "Minecraft-Tool"]);
        assert!(with_tools[..6].iter().all(Vec::is_empty), "{with_tools:?}");
        // A tool with another name leaves the app's own dot-folder alone.
        assert!(
            paths(&with_tools[6]).contains(&".minecraft"),
            "{with_tools:?}"
        );
        // Without the tool, the app's dot-folder is its own.
        let without = found(&home, &apps[4..5]);
        assert_eq!(paths(&without[0]), vec![".foobar"]);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn firefox_editions_never_get_each_others_shared_folders() {
        let home = sandbox("firefox");
        let lib = home.join("Library");
        write(&lib.join("Application Support/Firefox/Profiles/a.default-release/logins.json"));
        write(&lib.join("Application Support/Firefox/Profiles/b.dev-edition-default/logins.json"));
        write(&lib.join("Caches/Firefox/Profiles/a.default-release/cache2/x"));
        write(&lib.join("Caches/org.mozilla.firefoxdeveloperedition/x"));
        let firefox = app("Firefox", "Firefox", "org.mozilla.firefox");
        let editions = [
            firefox.clone(),
            app(
                "Firefox Developer Edition",
                "Firefox Developer Edition",
                "org.mozilla.firefoxdeveloperedition",
            ),
            app("Firefox Nightly", "Firefox Nightly", "org.mozilla.nightly"),
        ];
        let all = found(&home, &editions);
        assert!(all[0].is_empty(), "{all:?}");
        assert_eq!(
            paths(&all[1]),
            vec!["Library/Caches/org.mozilla.firefoxdeveloperedition"]
        );
        assert!(all[2].is_empty(), "{all:?}");

        // Alone, Firefox gets its cache but never the profiles.
        let alone = found(&home, &[firefox]);
        assert_eq!(paths(&alone[0]), vec!["Library/Caches/Firefox"]);
        let _ = fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let home = sandbox("links");
        let elsewhere = home.join("Elsewhere");
        write(&elsewhere.join("world.dat"));
        let support = home.join("Library/Application Support");
        fs::create_dir_all(&support).unwrap();
        std::os::unix::fs::symlink(&elsewhere, support.join("minecraft")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, home.join(".minecraft")).unwrap();
        let found = found(&home, &[minecraft()]);
        assert!(found[0].is_empty(), "{found:?}");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn caches_inside_a_leftover_keep_its_match() {
        let home = sandbox("caches");
        let lib = home.join("Library");
        write(&lib.join("Application Support/minecraft/Cache/x"));
        write(&lib.join("Caches/minecraft/x"));
        let leftovers = find_leftovers(&home, &[minecraft()], &HashSet::new()).remove(0);
        let caches = cache_paths(&lib, &leftovers);
        assert_eq!(caches.len(), 2, "{caches:?}");
        assert!(caches.iter().all(|c| c.matched_by == MatchKind::Name));
        let _ = fs::remove_dir_all(&home);
    }

    fn with_team(mut app: AppIdentity, team: &str) -> AppIdentity {
        app.team_id = Some(team.into());
        app
    }

    #[test]
    fn updater_extension_and_preference_files_are_found_by_id() {
        let home = sandbox("extensions");
        let lib = home.join("Library");
        for name in [
            "Caches/com.acme.notepad.ShipIt/update.zip",
            "Containers/com.acme.notepad.ShareExtension/Data/x",
            "Containers/com.acme.notepadpro.ShareExtension/Data/x",
            "Application Scripts/com.acme.notepad.FinderSync/x",
            "Application Scripts/ABCDE12345.com.acme.notepad/x",
            "Application Scripts/ZZZZZ99999.com.acme.notepad/x",
            "Preferences/com.acme.notepad.helper.plist",
            "Preferences/com.acme.notepad.plist.lockfile",
            "Preferences/com.acme.notepadpro.plist",
        ] {
            write(&lib.join(name));
        }
        let notepad = with_team(app("Notepad", "Notepad", "com.acme.notepad"), "ABCDE12345");
        let first = found(&home, std::slice::from_ref(&notepad));
        let mut list = paths(&first[0]);
        list.sort();
        assert_eq!(
            list,
            vec![
                "Library/Application Scripts/ABCDE12345.com.acme.notepad",
                "Library/Application Scripts/com.acme.notepad.FinderSync",
                "Library/Caches/com.acme.notepad.ShipIt",
                "Library/Containers/com.acme.notepad.ShareExtension",
                "Library/Preferences/com.acme.notepad.helper.plist",
            ]
        );
        assert!(
            first[0]
                .iter()
                .all(|(_, kind)| *kind == MatchKind::BundleId)
        );
        assert_eq!(
            kind_of(&lib, &lib.join("Caches/com.acme.notepad.ShipIt")),
            LeftoverKind::Cache
        );

        // An installed app whose id is longer claims its own extension, so neither gets it.
        write(&lib.join("Containers/com.acme.notepad.beta/Data/x"));
        let beta = app("Notepad Beta", "Notepad Beta", "com.acme.notepad.beta");
        let found = found(&home, &[notepad, beta]);
        assert!(
            !paths(&found[0]).iter().any(|p| p.ends_with("notepad.beta")),
            "{found:?}"
        );
        assert!(found[1].is_empty(), "{found:?}");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn team_group_containers_go_only_with_the_one_app_of_the_team() {
        let home = sandbox("teams");
        let lib = home.join("Library");
        write(&lib.join("Group Containers/UBF8T346G9.Office/db"));
        write(&lib.join("Group Containers/UBF8T346G9.com.microsoft.word/db"));
        let word = with_team(app("Word", "Word", "com.microsoft.word"), "UBF8T346G9");
        let alone = found(&home, std::slice::from_ref(&word));
        let mut list = alone[0].clone();
        list.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            list,
            vec![
                (
                    "Library/Group Containers/UBF8T346G9.Office".to_string(),
                    MatchKind::Team
                ),
                (
                    "Library/Group Containers/UBF8T346G9.com.microsoft.word".to_string(),
                    MatchKind::BundleId
                ),
            ]
        );
        // Another app of the same team could own the shared container too.
        let excel = with_team(app("Excel", "Excel", "com.microsoft.excel"), "UBF8T346G9");
        let shared = found(&home, &[word.clone(), excel]);
        assert_eq!(
            paths(&shared[0]),
            vec!["Library/Group Containers/UBF8T346G9.com.microsoft.word"]
        );
        assert!(shared[1].is_empty(), "{shared:?}");
        // Without a known team, nothing is taken by team.
        let unknown = found(&home, &[app("Word", "Word", "com.microsoft.word")]);
        assert_eq!(unknown[0].len(), 1, "{unknown:?}");
        assert!(has_team_named_items(&home));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn crash_reports_are_found_by_the_bundle_id_they_name() {
        let home = sandbox("crashes");
        let reports = home.join("Library/Logs/DiagnosticReports");
        let ips = |name: &str, id: &str| {
            let path = reports.join(name);
            fs::create_dir_all(&reports).unwrap();
            fs::write(
                &path,
                format!("{{\"app_name\":\"Notepad\",\"bundleID\":\"{id}\",\"bug_type\":\"309\"}}\n{{}}\n"),
            )
            .unwrap();
        };
        ips("Notepad-2026-01-02-030405.ips", "com.acme.notepad");
        ips("Notepad-2026-01-03-030405.ips", "com.other.notepad");
        ips("NotepadPro-2026-01-02-030405.ips", "com.acme.notepad");
        ips("Notepad.ips", "com.acme.notepad");
        fs::write(
            reports.join("NotepadCore_2026-01-02-030405_Mac.crash"),
            "Process:  NotepadCore [123]\nIdentifier:            com.acme.notepad\n",
        )
        .unwrap();
        fs::write(
            reports.join("Notepad-2026-01-02-030405.txt"),
            "com.acme.notepad",
        )
        .unwrap();
        let mut notepad = app("Notepad", "Notepad", "com.acme.notepad");
        notepad.executable = "NotepadCore".into();
        let found = found(&home, &[notepad]);
        let mut list = paths(&found[0]);
        list.sort();
        assert_eq!(
            list,
            vec![
                "Library/Logs/DiagnosticReports/Notepad-2026-01-02-030405.ips",
                "Library/Logs/DiagnosticReports/NotepadCore_2026-01-02-030405_Mac.crash",
            ]
        );
        assert_eq!(
            kind_of(
                &home.join("Library"),
                &reports.join("Notepad-2026-01-02-030405.ips")
            ),
            LeftoverKind::Logs
        );
        let _ = fs::remove_dir_all(&home);
    }
}
