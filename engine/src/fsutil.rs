use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Turns "~/x" into a full path under `home`. Other paths are returned as they are.
pub fn expand(raw: &str, home: &Path) -> PathBuf {
    let raw = raw.trim();
    if raw == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

/// Shows a path with "~" in place of the home folder.
pub fn tilde(path: &Path, home: &Path) -> String {
    if path == home {
        return "~".into();
    }
    match path.strip_prefix(home) {
        Ok(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub fn children(dir: &Path) -> Vec<PathBuf> {
    match fs::read_dir(dir) {
        Ok(rd) => rd.filter_map(|e| e.ok().map(|e| e.path())).collect(),
        Err(_) => Vec::new(),
    }
}

/// A real folder, not a link to one.
pub fn is_real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).map(|m| m.is_dir()).unwrap_or(false)
}

pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn extension(p: &Path) -> String {
    p.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Space a file really takes on disk.
pub fn allocated(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        meta.blocks() * 512
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

/// Total size on disk and the newest change inside. Links are not followed.
pub fn measure(target: &Path) -> (u64, Option<SystemTime>) {
    measure_until(target, &|| false)
}

/// Like [`measure`], but gives up early when `stop` returns true. Big folders
/// can take seconds, so a cancelled scan should not wait for them.
pub fn measure_until(target: &Path, stop: &dyn Fn() -> bool) -> (u64, Option<SystemTime>) {
    let Ok(top) = fs::symlink_metadata(target) else {
        return (0, None);
    };
    if !top.is_dir() {
        let size = if top.is_file() { allocated(&top) } else { 0 };
        return (size, top.modified().ok());
    }
    let mut total = 0u64;
    let mut newest = top.modified().ok();
    for (index, entry) in walkdir::WalkDir::new(target)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .flatten()
        .enumerate()
    {
        if index % 512 == 0 && stop() {
            break;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() {
            total += allocated(&meta);
        }
        if let Ok(m) = meta.modified()
            && newest.is_none_or(|n| m > n)
        {
            newest = Some(m);
        }
    }
    (total, newest)
}

pub fn days_since(date: Option<SystemTime>, now: SystemTime) -> i64 {
    match date {
        None => 9999,
        Some(d) => now
            .duration_since(d)
            .map(|x| (x.as_secs() / 86_400) as i64)
            .unwrap_or(0),
    }
}

pub fn unix_seconds(date: Option<SystemTime>) -> Option<f64> {
    date.and_then(|d| d.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
}
