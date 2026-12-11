//! Finds big files in the home folder so the user can decide what to keep.
//! Files on the "never delete" list are still listed, marked as protected,
//! because knowing where the space went is useful even when nothing may move.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use walkdir::{DirEntry, WalkDir};

use crate::fsutil;
use crate::model::{FileKind, LargeFile, LargeFilesRequest, LargeFilesResult};
use crate::options::Exclusions;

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
    let home = request
        .home
        .as_deref()
        .map(PathBuf::from)
        .unwrap_or_else(fsutil::home);
    let exclusions = Exclusions::new(&request.rules, &home);
    let now = SystemTime::now();
    let mut last_report = Instant::now();
    let mut items = Vec::new();

    let walker = WalkDir::new(&home)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| should_enter(e, &home));
    for entry in walker.flatten() {
        if last_report.elapsed() >= PROGRESS_EVERY {
            progress(&fsutil::tilde(entry.path(), &home));
            last_report = Instant::now();
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let size = fsutil::allocated(&meta);
        if size < request.min_size_bytes {
            continue;
        }
        let modified = meta.modified().ok();
        items.push(LargeFile {
            path: entry.path().to_string_lossy().into_owned(),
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

fn should_enter(entry: &DirEntry, home: &Path) -> bool {
    if !entry.file_type().is_dir() {
        return true;
    }
    let name = entry.file_name().to_string_lossy();
    if entry.depth() > 0 && name.starts_with('.') {
        return false;
    }
    if entry.depth() == 1
        && entry.path().parent() == Some(home)
        && SKIPPED_HOME_FOLDERS
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&name))
    {
        return false;
    }
    if name == "node_modules" {
        return false;
    }
    !PACKAGE_EXTENSIONS.contains(&fsutil::extension(entry.path()).as_str())
}

fn kind_of(path: &Path) -> FileKind {
    match fsutil::extension(path).as_str() {
        "mov" | "mp4" | "m4v" | "mkv" | "avi" | "webm" | "mts" | "braw" | "r3d" => FileKind::Video,
        "dmg" | "iso" | "img" | "pkg" | "vhd" | "vhdx" | "vmdk" | "qcow2" | "msi" => {
            FileKind::DiskImage
        }
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" => FileKind::Archive,
        "wav" | "aif" | "aiff" | "flac" | "mp3" | "m4a" => FileKind::Audio,
        "psd" | "psb" | "tif" | "tiff" | "raw" | "dng" | "cr3" | "nef" | "arw" => FileKind::Image,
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
}
