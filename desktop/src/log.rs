//! A small log file for bug reports. Release builds on Windows have no console,
//! so warnings and crashes go to `allclean.log` in the app's local data folder:
//! `%LOCALAPPDATA%\AllClean\logs` on Windows, `~/.local/share/AllClean/logs` on Linux.
//! It holds messages and code locations only, never file names from a scan.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Past this size the file moves to `allclean.log.old`, so it never grows unbounded.
const MAX_BYTES: u64 = 1024 * 1024;

pub fn path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("AllClean").join("logs").join("allclean.log"))
}

/// Writes crashes to the log before the default hook prints them.
pub fn init() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown".to_owned());
        line(&format!(
            "crash at {place}: {message} (AllClean {})",
            env!("CARGO_PKG_VERSION")
        ));
        default_hook(info);
    }));
}

/// Appends one timestamped line and echoes it to stderr.
pub fn line(message: &str) {
    eprintln!("{message}");
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent()
        && fs::create_dir_all(dir).is_err()
    {
        return;
    }
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = fs::rename(&path, path.with_extension("log.old"));
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{} {message}", timestamp());
    }
}

/// UTC time as `YYYY-MM-DD HH:MM:SS`, without a date crate.
fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (date, time) = format_utc(secs);
    format!("{date} {time}")
}

fn format_utc(secs: u64) -> (String, String) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{:02}:{:02}:{:02}", rem / 3_600, rem % 3_600 / 60, rem % 60),
    )
}

#[cfg(test)]
mod tests {
    use super::format_utc;

    #[test]
    fn formats_utc_dates() {
        assert_eq!(format_utc(0), ("1970-01-01".into(), "00:00:00".into()));
        assert_eq!(
            format_utc(1_765_486_800),
            ("2025-12-11".into(), "21:00:00".into())
        );
        assert_eq!(
            format_utc(951_782_400),
            ("2000-02-29".into(), "00:00:00".into())
        );
    }
}
