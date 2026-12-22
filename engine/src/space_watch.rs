//! The checks the menu bar (Mac) and tray (Windows, Linux) make now and then while the app
//! runs: is the disk getting full, and is it time to remind the person to scan. Both only
//! say when to post a notification. Nothing here scans or cleans.
//!
//! Low space is one alert per episode: once it was said, nothing more until the disk has
//! clearly recovered, so a disk that hovers around the line doesn't keep pinging.

use serde::{Deserialize, Serialize};

/// A disk counts as low when less than this share of it is free…
pub const LOW_SHARE_PERCENT: u64 = 10;
/// …or, on big disks, when less than this is free. 10% of 2 TB is far more than a system
/// needs to run well, so the line stops at 10 GB.
pub const LOW_CAP_BYTES: u64 = 10_000_000_000;
/// An episode ends when the free space is back above the line by this share of it.
const RECOVERY_MARGIN_PERCENT: u64 = 20;
/// The reminder to scan comes at most this often, and only when no scan ran meanwhile.
pub const REMINDER_EVERY_SECS: u64 = 7 * 86_400;

/// What the app knows at the time of a check. The app keeps `low_space_alerted` and
/// `last_reminder` between checks (and between launches) and passes them back each time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WatchRequest {
    /// Free and total bytes of the system disk. A total of 0 means it couldn't be read.
    pub free: u64,
    pub total: u64,
    /// A low space alert was already posted for the episode going on.
    pub low_space_alerted: bool,
    /// Seconds since 1970.
    pub now: u64,
    /// When the last scan ran, and when the last reminder was posted (seconds since 1970).
    pub last_scan: Option<u64>,
    pub last_reminder: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchVerdict {
    /// The free space is below the line right now.
    pub low_space: bool,
    /// Post the low space notification now.
    pub notify_low_space: bool,
    /// The value to keep for the next check.
    pub low_space_alerted: bool,
    /// The line, in bytes, for the notification's words.
    pub threshold: u64,
    /// Post the reminder to scan now (and keep `now` as the last reminder).
    pub remind_to_scan: bool,
}

/// Below this many free bytes, a disk of `total` bytes counts as low.
pub fn low_space_threshold(total: u64) -> u64 {
    (total / 100 * LOW_SHARE_PERCENT).min(LOW_CAP_BYTES)
}

/// Decides what to post. The app ignores the parts whose setting is off.
pub fn check(request: &WatchRequest) -> WatchVerdict {
    let threshold = low_space_threshold(request.total);
    let known = request.total > 0;
    let low_space = known && request.free < threshold;
    let recovered = known && request.free >= threshold + threshold / 100 * RECOVERY_MARGIN_PERCENT;
    let low_space_alerted = if low_space {
        true
    } else if recovered {
        false
    } else {
        request.low_space_alerted
    };
    WatchVerdict {
        low_space,
        notify_low_space: low_space && !request.low_space_alerted,
        low_space_alerted,
        threshold,
        remind_to_scan: reminder_due(request),
    }
}

/// A week after the later of the last scan and the last reminder. With neither, the app
/// should start counting from when the reminder was turned on, by passing that as
/// `last_reminder`; with nothing at all, it's due.
fn reminder_due(request: &WatchRequest) -> bool {
    let since = request.last_scan.max(request.last_reminder).unwrap_or(0);
    request.now >= since.saturating_add(REMINDER_EVERY_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    fn space(free: u64, total: u64, alerted: bool) -> WatchVerdict {
        check(&WatchRequest {
            free,
            total,
            low_space_alerted: alerted,
            now: 0,
            last_scan: Some(0),
            last_reminder: None,
        })
    }

    #[test]
    fn the_line_is_a_tenth_of_the_disk_up_to_ten_gigabytes() {
        assert_eq!(low_space_threshold(64 * GB), 6_400_000_000);
        assert_eq!(low_space_threshold(256 * GB), 10 * GB);
        assert_eq!(low_space_threshold(2_000 * GB), 10 * GB);
        assert_eq!(low_space_threshold(0), 0);
    }

    #[test]
    fn low_space_is_said_once_per_episode() {
        let total = 256 * GB;
        let first = space(8 * GB, total, false);
        assert!(first.low_space && first.notify_low_space && first.low_space_alerted);
        // Still low, a little worse or a little better: already said.
        for free in [5 * GB, 9 * GB] {
            let again = space(free, total, true);
            assert!(again.low_space && !again.notify_low_space && again.low_space_alerted);
        }
        // Just above the line: not recovered yet, so hovering there says nothing new.
        let hovering = space(11 * GB, total, true);
        assert!(!hovering.low_space && !hovering.notify_low_space && hovering.low_space_alerted);
        let back_down = space(9 * GB, total, hovering.low_space_alerted);
        assert!(!back_down.notify_low_space);
        // Clearly recovered: the episode ends, and the next one is said again.
        let recovered = space(13 * GB, total, true);
        assert!(!recovered.low_space_alerted);
        assert!(space(9 * GB, total, recovered.low_space_alerted).notify_low_space);
    }

    #[test]
    fn an_unread_disk_never_alerts() {
        let unknown = space(0, 0, false);
        assert!(!unknown.low_space && !unknown.notify_low_space);
        assert!(
            space(0, 0, true).low_space_alerted,
            "nothing is learned, so nothing changes"
        );
    }

    #[test]
    fn the_reminder_comes_a_week_after_the_last_scan_or_reminder() {
        let at = |now: u64, last_scan: Option<u64>, last_reminder: Option<u64>| {
            check(&WatchRequest {
                now,
                last_scan,
                last_reminder,
                ..WatchRequest::default()
            })
            .remind_to_scan
        };
        let week = REMINDER_EVERY_SECS;
        let start = 1_767_225_600;
        assert!(!at(start + week - 1, Some(start), None));
        assert!(at(start + week, Some(start), None));
        // Reminded yesterday: not again, even with no scan since.
        assert!(!at(
            start + 2 * week,
            Some(start),
            Some(start + 2 * week - 86_400)
        ));
        // A scan after the reminder moves the next one.
        assert!(!at(
            start + 2 * week,
            Some(start + week + 86_400),
            Some(start + week)
        ));
        assert!(at(start, None, None));
    }
}
