use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::l10n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    System,
    Browsers,
    Ai,
    Orphans,
    Developer,
    OldFiles,
    /// History, cookies and lists of recent items. Only scanned when the person turns it
    /// on in Settings, and nothing in it is ever ticked on its own.
    Privacy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagKind {
    Cache,
    Old,
    Gone,
    Info,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    Path,
    Pattern,
}

/// One "never delete" rule: a folder (with everything inside) or a name pattern like `*.psd`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub kind: RuleKind,
    pub value: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// Apps that are open right now. The interface fills this in, because each
/// system has its own way to ask.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RunningApps {
    pub bundle_ids: Vec<String>,
    pub names: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanRequest {
    pub lang: Lang,
    pub rules: Vec<Rule>,
    /// Leave alone anything changed in the last N days (caches excepted). 0 turns it off.
    pub skip_recent_days: i64,
    pub skip_dirty_worktrees: bool,
    pub skip_running_apps: bool,
    /// Folders where projects live. Empty means the defaults for this system.
    pub dev_roots: Vec<String>,
    pub running: RunningApps,
    /// Only for tests and the command line tool: scan a different home folder.
    pub home: Option<String>,
    /// Only for tests: a different temporary folder.
    pub temp_dir: Option<String>,
    /// Also lists browser history, cookies and recent items ([`Category::Privacy`]).
    /// Off unless the person turned it on in Settings.
    pub privacy: bool,
}

impl Default for ScanRequest {
    fn default() -> Self {
        ScanRequest {
            lang: Lang::En,
            rules: Vec::new(),
            skip_recent_days: 7,
            skip_dirty_worktrees: true,
            skip_running_apps: true,
            dev_roots: Vec::new(),
            running: RunningApps::default(),
            home: None,
            temp_dir: None,
            privacy: false,
        }
    }
}

/// What a privacy item holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PrivacyKind {
    History,
    Cookies,
    /// Pages a browser saved to show them faster.
    Cache,
    /// The lists of recently opened files the system keeps.
    RecentItems,
}

/// For an item of [`Category::Privacy`]: what it is, whose it is and what the person loses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyInfo {
    pub kind: PrivacyKind,
    /// The browser and its profile, like "Google Chrome (Ana)", or the system.
    pub owner: String,
    /// One sentence for the question before cleaning, like "You'll be signed out of every
    /// site in Google Chrome (Ana)."
    pub loss: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub path: String,
    pub name: String,
    pub category: Category,
    /// Bytes on disk.
    pub size: u64,
    /// Newest change inside, in seconds since 1970.
    pub modified: Option<f64>,
    pub age_days: i64,
    pub tag: String,
    pub tag_kind: TagKind,
    /// Recreated by its app, so it is safe for the one-click clean.
    pub safe_cache: bool,
    pub preselect: bool,
    /// For git worktrees: the main repository, to run `git worktree prune` afterwards.
    pub git_repo: Option<String>,
    /// Where to read the icon of the app that owns this item: the `.app` on a Mac, the
    /// program's `.exe` or `.ico` on Windows, a picture from the icon theme on Linux.
    /// Only ever read for its picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_icon: Option<String>,
    /// Shown so the person knows, but outside the places AllClean may change: never moved.
    #[serde(default)]
    pub read_only: bool,
    /// One line on what this is and what happens when it goes, for places worth a look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Only for items of [`Category::Privacy`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy: Option<PrivacyInfo>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub items: Vec<Item>,
    pub full_disk_access: bool,
    /// True when the scan was stopped before the end. `items` is empty then.
    #[serde(default)]
    pub cancelled: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrashTarget {
    pub path: String,
    /// For git worktrees: the main repository. The worktree is checked with git again
    /// right before it goes.
    pub git_repo: Option<String>,
    /// For git worktrees: the person chose it knowing it has work that is not in a commit,
    /// so that alone does not stop it. A locked worktree is refused anyway.
    pub changes_accepted: bool,
    /// For a duplicate: the copy that stays. The item goes only while that copy is still
    /// there, as another file of the same size.
    pub duplicate_of: Option<String>,
    /// An item of [`Category::Privacy`]. The engine finds its files again, removes only
    /// those, and refuses it while its browser is open.
    pub privacy: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrashRequest {
    pub items: Vec<TrashTarget>,
    /// The "never delete" list. Protected items are refused here too, not only in the scan.
    pub rules: Vec<Rule>,
    /// Deletes for good instead of moving to the Trash. Only when the person chose it.
    #[serde(default)]
    pub permanent: bool,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: a different temporary folder.
    pub temp_dir: Option<String>,
    /// Roots of other disks (not the system disk) the person chose to clean inside, like
    /// `/Volumes/Backup` or `D:\`. The engine checks each against its own list of mounted
    /// disks and ignores any that isn't one. Empty keeps cleaning to the usual places.
    pub volumes: Vec<String>,
    /// Apps open right now. A privacy item whose browser is among them is refused.
    pub running: RunningApps,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashResult {
    /// Paths moved to the Trash or deleted, and completed sweeps (see `skipped`).
    pub done: Vec<String>,
    pub failed: Vec<String>,
    /// Requested paths already gone when cleanup attempted them; do not count their bytes.
    #[serde(default)]
    pub missing: Vec<String>,
    /// Paths the engine would not touch: protected, or outside the places AllClean cleans.
    #[serde(default)]
    pub refused: Vec<String>,
    /// Entries inside a cleaned folder that stayed: in use, locked, changed since the scan
    /// or refused by the system. Normal for temporary folders, so not an error.
    #[serde(default)]
    pub skipped: usize,
    /// Bytes those skipped entries hold. Kept for older interfaces: `swept_bytes` is exact.
    #[serde(default)]
    pub skipped_bytes: u64,
    /// For each folder in `done` that is cleaned from the inside (like the temporary
    /// folder): the bytes that really went. Entries changed since the scan, in use or
    /// refused add nothing, so this replaces that item's scanned size.
    #[serde(default)]
    pub swept_bytes: BTreeMap<String, u64>,
    /// What went to the Trash, for emptying just that from the Trash or putting it back
    /// later in this session. Absent when deleting for good, or when nothing went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<crate::receipts::Receipt>,
    /// Why each path in `failed` or `refused` stayed, when the engine can tell. Missing
    /// from older engines, and a path without an entry has no known reason.
    #[serde(default)]
    pub reasons: BTreeMap<String, FailReason>,
}

/// Why an item a cleanup asked for stayed where it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FailReason {
    /// Another program has it open or locked.
    InUse,
    /// The system did not let AllClean remove it.
    NoPermission,
    /// It is in "never delete", or holds something that is.
    Protected,
    /// It is outside the places AllClean cleans.
    OutsidePlaces,
    /// A worktree that got work since the scan, or that git keeps locked.
    WorktreeChanged,
    /// The copy to keep is gone or changed, so this one stays.
    KeptCopyGone,
    /// The system refused it for another reason.
    Other,
}

impl TrashResult {
    /// The space the cleaned items took, from their scanned `sizes` (path, bytes): what is
    /// `done`, with each swept folder counted by what really left it.
    pub fn freed_bytes(&self, sizes: &[(String, u64)]) -> u64 {
        sizes
            .iter()
            .filter(|(path, _)| self.done.contains(path))
            .map(|(path, size)| self.swept_bytes.get(path).copied().unwrap_or(*size))
            .fold(0, u64::saturating_add)
    }
}

/// Starting settings for a new install on this system.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Defaults {
    pub rules: Vec<Rule>,
    pub dev_roots: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppsRequest {
    pub lang: Lang,
    pub rules: Vec<Rule>,
    pub running: RunningApps,
    /// Bundle id of the app asking, so it never lists itself.
    pub own_bundle_id: String,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: folders to look for apps in, in place of the system ones.
    pub app_dirs: Vec<String>,
    /// Only for tests: folders of apps that are never listed but whose files count as taken,
    /// in place of `/System/Applications`. Used only with `app_dirs`.
    pub system_app_dirs: Vec<String>,
    /// Only for tests: a folder standing for the disk's root, so `<root>/Library` is read in
    /// place of `/Library`. With a different `home` and no root, nothing outside the home
    /// folder is looked at.
    pub system_root: Option<String>,
}

impl Default for AppsRequest {
    fn default() -> Self {
        AppsRequest {
            lang: Lang::En,
            rules: Vec::new(),
            running: RunningApps::default(),
            own_bundle_id: String::new(),
            home: None,
            app_dirs: Vec::new(),
            system_app_dirs: Vec::new(),
            system_root: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Leftover {
    pub path: String,
    pub size: u64,
    #[serde(default)]
    pub kind: LeftoverKind,
    /// How the file was tied to the app. Only an exact bundle id match is sure enough to
    /// remove without the person looking at it first.
    #[serde(default)]
    pub matched_by: MatchKind,
}

/// How a leftover was tied to its app.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    /// Its name is the app's bundle id, like `~/Library/Containers/<bundle id>`.
    #[default]
    BundleId,
    /// Its name is the app's name, like `~/Library/Application Support/minecraft` for the
    /// Minecraft Launcher. Likely the app's, but worth a look before it goes.
    Name,
    /// Its name starts with the team id that signs the app, like
    /// `~/Library/Group Containers/<team id>.shared`, and no other installed app is signed by
    /// that team. Likely the app's, but worth a look before it goes.
    Team,
}

/// What a file an app keeps in the Library holds, so it can be cleared on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftoverKind {
    /// Rebuilt by the app: caches and saved window state.
    Cache,
    /// Logins, documents, databases: what makes the app yours.
    #[default]
    Data,
    /// Preferences.
    Settings,
    Logs,
}

/// An installed app with the files it keeps in the user's Library.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub path: String,
    pub name: String,
    pub bundle_id: String,
    pub version: Option<String>,
    pub size: u64,
    pub leftovers: Vec<Leftover>,
    pub leftover_size: u64,
    /// Caches only, some of them inside the data folders listed in `leftovers`. Clearing
    /// these keeps the person's logins and settings.
    #[serde(default)]
    pub caches: Vec<Leftover>,
    #[serde(default)]
    pub cache_size: u64,
    pub running: bool,
    /// What the app left outside the home folder, which only an administrator can remove:
    /// launch daemons, helper tools, receipts. Never removed unless the person ticks them.
    #[serde(default)]
    pub system_leftovers: Vec<SystemLeftover>,
    /// The folder holding the app in an Applications folder (like `/Applications/Adobe X`),
    /// when it holds nothing else. Removed once the app is gone, if it is empty by then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor_folder: Option<String>,
}

/// Something an app left outside the home folder. Removing it needs the administrator's
/// password, and it is deleted for good.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemLeftover {
    pub kind: SystemLeftoverKind,
    /// The file's absolute path. For a receipt, the package id, like `com.acme.app.pkg`.
    pub path: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemLeftoverKind {
    /// `/Library/LaunchDaemons/<bundle id>….plist`
    LaunchDaemon,
    /// `/Library/LaunchAgents/<bundle id>….plist`
    LaunchAgent,
    /// `/Library/PrivilegedHelperTools/<bundle id>…`
    HelperTool,
    /// `/Library/Application Support/<app or vendor>`
    AppSupport,
    /// An installer package's receipt, forgotten with `pkgutil --forget`.
    Receipt,
}

/// Removes what an app left outside the home folder, behind one administrator prompt.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemRemovalRequest {
    /// The app the items belong to, as the listing gave it. Each item must still be one the
    /// uninstaller would find for this app, or it is refused.
    pub name: String,
    pub file_stem: String,
    pub bundle_id: String,
    pub items: Vec<SystemLeftover>,
    /// Shown in the password prompt.
    pub prompt: String,
    /// Only for tests: a folder standing for the disk's root.
    pub system_root: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemRemovalResult {
    /// Paths (or package ids) that are gone.
    pub done: Vec<String>,
    /// Still there: refused, or the system kept them.
    pub failed: Vec<String>,
    /// The person closed the password prompt. Nothing was removed.
    #[serde(default)]
    pub cancelled: bool,
}

/// Stops the user's launch agents an uninstall is about to remove, so they don't keep running
/// from the Trash.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UnloadAgentsRequest {
    /// Files in `~/Library/LaunchAgents`. Anything else is ignored.
    pub paths: Vec<String>,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnloadAgentsResult {
    pub unloaded: Vec<String>,
}

/// Removes the folder an uninstalled app sat in, like `/Applications/Adobe X`, when it holds
/// nothing but a `.DS_Store`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EmptyFolderRequest {
    pub path: String,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: the Applications folders, in place of the system ones.
    pub app_dirs: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmptyFolderResult {
    pub removed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppsResult {
    pub apps: Vec<InstalledApp>,
    /// False on systems where the uninstaller is not available yet.
    pub supported: bool,
    /// True when the listing was stopped before the end. `apps` is empty then.
    #[serde(default)]
    pub cancelled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LargeFilesRequest {
    pub lang: Lang,
    pub rules: Vec<Rule>,
    pub min_size_bytes: u64,
    pub limit: usize,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Where to look: the home folder (the default) or the root of another mounted disk
    /// from the volume list. Any other folder is refused with an empty result.
    pub root: Option<String>,
    /// Only files neither changed nor opened for this many days, where the system keeps both.
    pub min_age_days: Option<u32>,
}

impl Default for LargeFilesRequest {
    fn default() -> Self {
        LargeFilesRequest {
            lang: Lang::En,
            rules: Vec::new(),
            min_size_bytes: 500 * 1000 * 1000,
            limit: 200,
            home: None,
            root: None,
            min_age_days: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileKind {
    Video,
    DiskImage,
    Archive,
    Audio,
    Image,
    Other,
    Document,
    AppOrInstaller,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFile {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: Option<f64>,
    pub age_days: i64,
    pub kind: FileKind,
    /// Inside the "never delete" list: shown so the user knows, but never moved.
    pub protected: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFilesResult {
    pub items: Vec<LargeFile>,
}

/// Asks for the mounted disks. `lang` names the ones without a label of their own.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VolumesRequest {
    pub lang: Lang,
}

/// A mounted disk a person would recognise: the system disk, another partition or a drive.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub name: String,
    /// Where the disk is mounted: `/`, `/Volumes/Backup`, `D:\`.
    pub path: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// The disk the system starts from. AllClean only cleans its usual places there.
    pub is_system: bool,
    pub is_removable_or_external: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumesResult {
    pub volumes: Vec<Volume>,
}

/// Asks for a map of where the space goes under one folder, like a space lens.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DiskMapRequest {
    /// Names the folded "other" nodes.
    pub lang: Lang,
    pub rules: Vec<Rule>,
    /// The home folder (the default) or the root of another mounted disk from the volume
    /// list. Any other folder is refused with an empty result.
    pub root: Option<String>,
    /// Levels of folders below the root to show (1 to 6).
    pub max_depth: u32,
    /// Children smaller than this share of their parent (0.005 is 0.5%) are folded into "other".
    pub min_share: f64,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: a different temporary folder.
    pub temp_dir: Option<String>,
}

impl Default for DiskMapRequest {
    fn default() -> Self {
        DiskMapRequest {
            lang: Lang::En,
            rules: Vec::new(),
            root: None,
            max_depth: 3,
            min_share: 0.005,
            home: None,
            temp_dir: None,
        }
    }
}

/// One folder or file in the disk map, with its biggest children first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskNode {
    pub name: String,
    /// Empty for an "other" node, which stands for several small items and is not a place.
    pub path: String,
    /// Bytes on disk, everything inside included.
    pub size: u64,
    pub is_dir: bool,
    /// The engine would refuse to move it (kept folder, system folder, "never delete" list).
    pub protected: bool,
    pub children: Vec<DiskNode>,
    /// Only on an "other" node: how many items it stands for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_count: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskMapResult {
    /// None when the root was refused or the map was stopped.
    pub root: Option<DiskNode>,
    /// Folders that could not be read and were left out.
    pub skipped_folders: u64,
    pub cancelled: bool,
}

/// Asks for files with exactly the same contents.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DuplicatesRequest {
    pub rules: Vec<Rule>,
    /// The home folder (the default) or the root of another mounted disk from the volume
    /// list. Any other folder is refused with an empty result.
    pub root: Option<String>,
    pub min_size_bytes: u64,
    /// Groups returned at most, the ones that waste the most space first.
    pub limit: usize,
    /// Only for tests: a different home folder.
    pub home: Option<String>,
    /// Only for tests: a different temporary folder.
    pub temp_dir: Option<String>,
}

impl Default for DuplicatesRequest {
    fn default() -> Self {
        DuplicatesRequest {
            rules: Vec::new(),
            root: None,
            min_size_bytes: 1000 * 1000,
            limit: 500,
            home: None,
            temp_dir: None,
        }
    }
}

/// One copy in a group of identical files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateFile {
    pub path: String,
    pub name: String,
    /// Last change, in seconds since 1970.
    pub modified: Option<f64>,
    /// The engine would refuse to move this copy.
    pub protected: bool,
    /// The copy the engine suggests keeping: exactly one per group. Nothing is chosen for
    /// removal here; the interface decides.
    pub keep: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroup {
    /// Bytes of one copy.
    pub size: u64,
    /// Space the extra copies take: size × (copies − 1).
    pub wasted: u64,
    /// Every copy found, the suggested one to keep first. Very large groups are cut short,
    /// but `wasted` still counts every copy.
    pub files: Vec<DuplicateFile>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatesResult {
    pub groups: Vec<DuplicateGroup>,
    /// Space all extra copies take, groups left out by the limit included.
    pub wasted_bytes: u64,
    /// More groups were found than the limit allowed.
    pub truncated: bool,
    /// True when the search was stopped before the end. `groups` is empty then.
    pub cancelled: bool,
    /// Space of copies left out because the file system cloned them from a listed copy
    /// (APFS on a Mac): they share its blocks, so removing them frees next to nothing.
    #[serde(default)]
    pub cloned_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leftover_without_a_match_reads_as_a_bundle_id_match() {
        let old: Leftover =
            serde_json::from_str(r#"{"path":"/x","size":1,"kind":"data"}"#).unwrap();
        assert_eq!(old.matched_by, MatchKind::BundleId);
        let by_name = Leftover {
            matched_by: MatchKind::Name,
            ..old
        };
        let json = serde_json::to_value(&by_name).unwrap();
        assert_eq!(json["matchedBy"], "name");
    }
}
