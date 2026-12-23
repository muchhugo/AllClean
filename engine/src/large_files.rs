//! Finds big files in the home folder, or on another disk, so the user can decide what
//! to keep. Files on the "never delete" list are still listed, marked as protected,
//! because knowing where the space went is useful even when nothing may move.

use std::fs::Metadata;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use walkdir::{DirEntry, WalkDir};

use crate::fsutil;
use crate::guard;
use crate::model::{FileKind, LargeFile, LargeFilesRequest, LargeFilesResult};
use crate::options::Exclusions;
use crate::scan_root::{self, ScanRoot};

/// Folders whose contents belong to an app or a library and are not files to judge one by one.
const PACKAGE_EXTENSIONS: &[&str] = &[
    "app",
    "bundle",
    "framework",
    "photoslibrary",
    "photolibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
    "logicx",
    "band",
    "lrlibrary",
    "lrdata",
    "xcarchive",
    "sparsebundle",
    "vmwarevm",
    "pvm",
    "utm",
];

const SKIPPED_HOME_FOLDERS: &[&str] = &["Library", "AppData", ".Trash"];

const PROGRESS_EVERY: Duration = Duration::from_millis(80);

pub fn find_large_files(
    request: &LargeFilesRequest,
    progress: &mut dyn FnMut(&str),
) -> LargeFilesResult {
    find_large_files_cancellable(request, progress, &AtomicBool::new(false))
}

/// Same as [`find_large_files`], but stops soon after `cancel` becomes true. A stopped
/// search returns only what it found so far, so a caller that cancels throws it away.
pub(crate) fn find_large_files_cancellable(
    request: &LargeFilesRequest,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> LargeFilesResult {
    let home = request
        .home
        .as_deref()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(fsutil::home);
    match scan_root::resolve(request.root.as_deref(), &home) {
        Some(root) => find_in(request, &root, &home, progress, cancel),
        None => LargeFilesResult::default(),
    }
}

/// Big files under `root`, which the caller already checked.
pub(crate) fn find_in(
    request: &LargeFilesRequest,
    root: &ScanRoot,
    home: &Path,
    progress: &mut dyn FnMut(&str),
    cancel: &AtomicBool,
) -> LargeFilesResult {
    let exclusions = Exclusions::new(&request.rules, home);
    let now = SystemTime::now();
    let min_age = request.min_age_days.map_or(0, i64::from);
    let mut last_report = Instant::now();
    let mut items = Vec::new();

    for entry in walk(root) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if last_report.elapsed() >= PROGRESS_EVERY {
            progress(&fsutil::tilde(entry.path(), home));
            last_report = Instant::now();
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Some(path) = fsutil::utf8_path(entry.path()) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else { continue };
        let size = fsutil::allocated(&meta);
        if size < request.min_size_bytes {
            continue;
        }
        if min_age > 0 && fsutil::days_since(last_used(&meta), now) < min_age {
            continue;
        }
        let modified = meta.modified().ok();
        items.push(LargeFile {
            path,
            name: fsutil::file_name(entry.path()),
            size,
            modified: fsutil::unix_seconds(modified),
            age_days: fsutil::days_since(modified, now),
            kind: kind_of(entry.path()),
            protected: exclusions.is_excluded(entry.path()),
        });
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.size));
    items.truncate(request.limit.max(1));
    LargeFilesResult { items }
}

/// Every entry under `root` worth judging one by one. Links are not followed, and the walk
/// stays on the disk it starts on: a network share or another disk mounted in the home
/// folder is not read file by file.
pub(crate) fn walk(root: &ScanRoot) -> impl Iterator<Item = DirEntry> + use<> {
    let is_volume = root.is_volume();
    WalkDir::new(&root.path)
        .follow_links(false)
        .same_file_system(true)
        .into_iter()
        .filter_entry(move |e| should_enter(e, is_volume))
        .flatten()
}

/// The later of the last change and the last read, where the system keeps them.
fn last_used(meta: &Metadata) -> Option<SystemTime> {
    match (meta.modified().ok(), meta.accessed().ok()) {
        (Some(modified), Some(accessed)) => Some(modified.max(accessed)),
        (modified, accessed) => modified.or(accessed),
    }
}

fn should_enter(entry: &DirEntry, is_volume: bool) -> bool {
    if !entry.file_type().is_dir() {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if entry.depth() > 0 && name.starts_with('.') {
        return false;
    }
    if entry.depth() == 1 && is_skipped_top_folder(&name, is_volume) {
        return false;
    }
    if name == "node_modules" {
        return false;
    }
    !PACKAGE_EXTENSIONS.contains(&fsutil::extension(entry.path()).as_str())
}

fn is_skipped_top_folder(name: &str, is_volume: bool) -> bool {
    if is_volume {
        return guard::is_volume_system_folder(name);
    }
    SKIPPED_HOME_FOLDERS
        .iter()
        .any(|s| s.eq_ignore_ascii_case(name))
}

pub(crate) fn kind_of(path: &Path) -> FileKind {
    match fsutil::extension(path).as_str() {
        "mov" | "mp4" | "m4v" | "mkv" | "avi" | "webm" | "mts" | "m2ts" | "braw" | "r3d"
        | "wmv" | "flv" | "mpg" | "mpeg" | "3gp" | "prores" => FileKind::Video,
        "dmg" | "iso" | "img" | "vhd" | "vhdx" | "vmdk" | "qcow2" | "vdi" | "sparseimage" => {
            FileKind::DiskImage
        }
        "pkg" | "mpkg" | "msi" | "msix" | "appx" | "exe" | "appimage" | "deb" | "rpm" | "apk"
        | "ipa" | "xip" | "flatpakref" | "snap" => FileKind::AppOrInstaller,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" | "lz4" | "cab" => {
            FileKind::Archive
        }
        "wav" | "aif" | "aiff" | "flac" | "mp3" | "m4a" | "aac" | "ogg" | "opus" | "wma"
        | "alac" => FileKind::Audio,
        "psd" | "psb" | "tif" | "tiff" | "raw" | "dng" | "cr2" | "cr3" | "nef" | "arw" | "orf"
        | "raf" | "jpg" | "jpeg" | "png" | "heic" | "heif" | "gif" | "webp" | "bmp" | "exr" => {
            FileKind::Image
        }
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "key" | "pages" | "numbers"
        | "odt" | "ods" | "odp" | "rtf" | "epub" | "csv" | "txt" => FileKind::Document,
        _ => FileKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Rule, RuleKind};
    use std::fs;

    fn write(path: &Path, bytes: usize) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![7u8; bytes]).unwrap();
    }

    #[test]
    fn finds_big_files_and_marks_protected_ones() {
        let home = std::env::temp_dir().join(format!("allclean-large-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write(&home.join("Downloads/movie.mp4"), 3_000_000);
        write(&home.join("Movies/clip.mov"), 2_500_000);
        write(&home.join("Downloads/small.txt"), 10_000);
        write(&home.join("Library/Caches/big.bin"), 3_000_000);
        write(&home.join(".hidden/big.bin"), 3_000_000);
        write(
            &home.join("Photos.photoslibrary/originals/a.heic"),
            3_000_000,
        );
        write(&home.join("dev/app/node_modules/big.bin"), 3_000_000);

        let request = LargeFilesRequest {
            rules: vec![Rule {
                kind: RuleKind::Path,
                value: "~/Movies".into(),
                note: String::new(),
            }],
            min_size_bytes: 1_000_000,
            home: Some(home.to_string_lossy().into_owned()),
            ..LargeFilesRequest::default()
        };
        let result = find_large_files(&request, &mut |_| {});
        let names: Vec<&str> = result.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["movie.mp4", "clip.mov"]);
        assert_eq!(result.items[0].kind, FileKind::Video);
        assert!(!result.items[0].protected);
        assert!(result.items[1].protected);
        let _ = fs::remove_dir_all(&home);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn names_that_are_not_text_are_left_out() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let home = std::env::temp_dir().join(format!("allclean-large-utf8-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write(
            &home
                .join("Downloads")
                .join(OsStr::from_bytes(b"movie-\xff.mp4")),
            3_000_000,
        );
        write(&home.join("Downloads/movie.mp4"), 3_000_000);
        let request = LargeFilesRequest {
            min_size_bytes: 1_000_000,
            home: Some(home.to_string_lossy().into_owned()),
            ..LargeFilesRequest::default()
        };
        let result = find_large_files(&request, &mut |_| {});
        let names: Vec<&str> = result.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["movie.mp4"]);
        let _ = fs::remove_dir_all(&home);
    }

    fn set_times(path: &Path, days_ago: u64) {
        let when = SystemTime::now() - Duration::from_secs(days_ago * 86_400);
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_times(fs::FileTimes::new().set_accessed(when).set_modified(when))
            .unwrap();
    }

    #[test]
    fn looks_on_another_disk_without_its_system_folders() {
        let base = fsutil::real_path(&std::env::temp_dir())
            .join(format!("allclean-large-vol-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let home = base.join("home");
        let disk = base.join("disk");
        fs::create_dir_all(&home).unwrap();
        write(&disk.join("Library/render.mov"), 2_000_000);
        write(&disk.join("Installers/setup.pkg"), 2_000_000);
        write(&disk.join("System Volume Information/blob"), 2_000_000);
        write(&disk.join("$RECYCLE.BIN/old.zip"), 2_000_000);
        write(&disk.join(".Spotlight-V100/index"), 2_000_000);
        write(&disk.join("Program Files (x86)/app.exe"), 2_000_000);

        let request = LargeFilesRequest {
            min_size_bytes: 1_000_000,
            ..LargeFilesRequest::default()
        };
        let root = ScanRoot {
            path: disk.clone(),
            kind: scan_root::RootKind::Volume,
        };
        let result = find_in(&request, &root, &home, &mut |_| {}, &AtomicBool::new(false));
        let mut names: Vec<&str> = result.items.iter().map(|i| i.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["render.mov", "setup.pkg"]);
        let pkg = result.items.iter().find(|i| i.name == "setup.pkg").unwrap();
        assert_eq!(pkg.kind, FileKind::AppOrInstaller);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn refuses_a_root_that_is_not_home_or_a_disk() {
        let home = std::env::temp_dir().join(format!("allclean-large-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write(&home.join("Downloads/movie.mp4"), 2_000_000);
        let elsewhere = home.join("Downloads");
        let request = |root: Option<String>| LargeFilesRequest {
            min_size_bytes: 1_000_000,
            home: Some(home.to_string_lossy().into_owned()),
            root,
            ..LargeFilesRequest::default()
        };
        let text = |p: &Path| Some(p.to_string_lossy().into_owned());
        assert!(
            find_large_files(&request(text(&elsewhere)), &mut |_| {})
                .items
                .is_empty()
        );
        assert!(
            find_large_files(&request(Some("relative".into())), &mut |_| {})
                .items
                .is_empty()
        );
        assert_eq!(
            find_large_files(&request(text(&home)), &mut |_| {})
                .items
                .len(),
            1
        );
        assert_eq!(find_large_files(&request(None), &mut |_| {}).items.len(), 1);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn keeps_only_files_unused_for_long_enough() {
        let home = std::env::temp_dir().join(format!("allclean-large-age-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let old = home.join("Downloads/old.iso");
        let fresh = home.join("Downloads/fresh.iso");
        write(&old, 2_000_000);
        write(&fresh, 2_000_000);
        set_times(&old, 400);
        set_times(&fresh, 3);
        let request = LargeFilesRequest {
            min_size_bytes: 1_000_000,
            home: Some(home.to_string_lossy().into_owned()),
            min_age_days: Some(180),
            ..LargeFilesRequest::default()
        };
        let result = find_large_files(&request, &mut |_| {});
        let names: Vec<&str> = result.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["old.iso"]);
        assert!(result.items[0].age_days >= 399);
        assert_eq!(result.items[0].kind, FileKind::DiskImage);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_cancelled_search_stops_before_reading_anything() {
        let home = std::env::temp_dir().join(format!("allclean-large-stop-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        write(&home.join("Downloads/movie.mp4"), 2_000_000);
        let request = LargeFilesRequest {
            min_size_bytes: 1_000_000,
            home: Some(home.to_string_lossy().into_owned()),
            ..LargeFilesRequest::default()
        };
        let stopped = find_large_files_cancellable(&request, &mut |_| {}, &AtomicBool::new(true));
        assert!(stopped.items.is_empty());
        assert_eq!(find_large_files(&request, &mut |_| {}).items.len(), 1);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn kinds_from_extensions() {
        for (name, kind) in [
            ("a.MKV", FileKind::Video),
            ("a.heic", FileKind::Image),
            ("a.flac", FileKind::Audio),
            ("a.7z", FileKind::Archive),
            ("a.vmdk", FileKind::DiskImage),
            ("a.pdf", FileKind::Document),
            ("a.msi", FileKind::AppOrInstaller),
            ("a.AppImage", FileKind::AppOrInstaller),
            ("a.bin", FileKind::Other),
            ("noext", FileKind::Other),
        ] {
            assert_eq!(kind_of(Path::new(name)), kind, "{name}");
        }
    }
}
