//! The helper itself: what runs as administrator after the person types the password.
//!
//! It reads the request, checks each place again against the allow-list, and cleans only
//! what passes. Removal never follows a link: an entry that is a link goes as a link, and
//! folders are removed with the standard library's `remove_dir_all`, which works through
//! open folder handles, so swapping a folder for a link mid-clean can't send it elsewhere.

use std::io;
use std::path::{Path, PathBuf};

use super::allow::{Action, AllowList, Place};
use super::request::{self, Outcome, Request};
use crate::fsutil;
use crate::options::Exclusions;
use crate::sweep::{self, Sweep};

/// Exit codes of the helper. Kept away from 126 and 127, which pkexec uses itself.
pub const EXIT_OK: i32 = 0;
pub const EXIT_BAD_REQUEST: i32 = 2;
pub const EXIT_NO_ANSWER: i32 = 3;

/// What happened to the Windows Update service before its cache was swept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceStop {
    /// It wasn't running: nothing to start again afterwards.
    WasStopped,
    /// Stopped now: start it again afterwards.
    StoppedNow,
    /// Still running, or it couldn't be asked: leave the cache alone.
    Busy,
}

/// The parts of the system the helper uses besides files, so tests can stand in for them.
pub trait Host {
    /// The system's own tool `name`, only from the system's folders and only when it
    /// belongs to the administrator.
    fn find_tool(&self, name: &str) -> Option<PathBuf>;
    /// Runs the tool and says whether it ended well.
    fn run_tool(&self, tool: &Path, args: &[&str]) -> bool;
    fn stop_update_service(&self) -> ServiceStop;
    fn start_update_service(&self);
}

/// Runs one request: reads the file at `request_path`, cleans what passes and writes the
/// answer next to it. Returns the exit code.
pub fn run(request_path: &Path, owner: Option<u32>, allow: &AllowList, host: &dyn Host) -> i32 {
    let request = match request::read_request_file(request_path, owner)
        .and_then(|bytes| request::parse_request(&bytes))
    {
        Ok(request) => request,
        Err(_) => return EXIT_BAD_REQUEST,
    };
    let outcome = clean(&request, allow, host);
    // The file's folder was checked as private and ours just above.
    let dir = request_path.parent().unwrap_or(request_path);
    match request::write_outcome(dir, &outcome) {
        Ok(()) => EXIT_OK,
        Err(_) => EXIT_NO_ANSWER,
    }
}

/// Cleans each place of the request that the allow-list accepts.
pub fn clean(request: &Request, allow: &AllowList, host: &dyn Host) -> Outcome {
    let home = request
        .home
        .as_deref()
        .map(PathBuf::from)
        .filter(|h| h.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/nonexistent-home"));
    let exclusions = Exclusions::new(&request.rules, &home);
    let mut outcome = Outcome::default();
    let mut seen = Vec::new();
    for raw in &request.places {
        let place = match allow.check(raw) {
            Ok(place) if !seen.contains(&place.path) => place,
            _ => {
                outcome.refused.push(raw.clone());
                continue;
            }
        };
        seen.push(place.path.clone());
        match clean_place(place, &exclusions, host) {
            Step::Done(freed) => {
                outcome.done.push(raw.clone());
                outcome.freed.insert(raw.clone(), freed);
            }
            Step::Failed => outcome.failed.push(raw.clone()),
            Step::Refused => outcome.refused.push(raw.clone()),
            Step::UpdateServiceBusy => {
                outcome.failed.push(raw.clone());
                outcome.update_service_busy = true;
            }
        }
    }
    outcome
}

enum Step {
    Done(u64),
    Failed,
    Refused,
    UpdateServiceBusy,
}

fn clean_place(place: &Place, exclusions: &Exclusions, host: &dyn Host) -> Step {
    let path = &place.path;
    // The place itself, or a folder holding it, is on the "never delete" list.
    if exclusions.is_inside_excluded(path) {
        return Step::Refused;
    }
    let protects_inside = exclusions.is_excluded(path) || exclusions.holds_pattern_match(path);
    match place.action {
        Action::Sweep(sweep) => sweep_place(path, &sweep, exclusions),
        Action::File => remove_file_place(path),
        Action::Tool {
            name,
            args,
            fallback,
        } => {
            let tool = if protects_inside {
                None
            } else {
                host.find_tool(name)
            };
            match (tool, fallback) {
                (Some(tool), _) => run_tool(path, &tool, args, host),
                (None, Some(sweep)) => sweep_place(path, &sweep, exclusions),
                (None, None) if protects_inside => Step::Refused,
                (None, None) => Step::Failed,
            }
        }
        Action::WindowsUpdate(sweep) => match host.stop_update_service() {
            ServiceStop::Busy => Step::UpdateServiceBusy,
            stop => {
                let step = sweep_place(path, &sweep, exclusions);
                if stop == ServiceStop::StoppedNow {
                    host.start_update_service();
                }
                step
            }
        },
    }
}

fn run_tool(path: &Path, tool: &Path, args: &[&str], host: &dyn Host) -> Step {
    let before = fsutil::measure(path).0;
    if !host.run_tool(tool, args) {
        return Step::Failed;
    }
    Step::Done(before.saturating_sub(fsutil::measure(path).0))
}

fn sweep_place(path: &Path, rule: &Sweep, exclusions: &Exclusions) -> Step {
    let allowed = |entry: &Path| {
        !exclusions.is_excluded(entry)
            && !exclusions.holds_pattern_match(entry)
            && !belongs_to_a_service(entry)
    };
    let outcome = sweep::clean(path, rule, &allowed, &remove_entry);
    if outcome.removed == 0 && outcome.skipped > 0 {
        Step::Failed
    } else {
        Step::Done(outcome.removed_bytes)
    }
}

/// systemd keeps a private temporary folder for each service under `/var/tmp`.
fn belongs_to_a_service(entry: &Path) -> bool {
    fsutil::file_name(entry).starts_with("systemd-private-")
}

fn remove_file_place(path: &Path) -> Step {
    let size = fsutil::measure(path).0;
    match std::fs::remove_file(path) {
        Ok(()) => Step::Done(size),
        Err(_) => Step::Failed,
    }
}

/// Removes one entry of a swept place. A link (or junction) goes itself; a real folder
/// goes with `remove_dir_all`, which never follows links inside.
fn remove_entry(entry: &Path) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(entry)?;
    if meta.is_dir() && !super::allow::is_link(&meta) {
        std::fs::remove_dir_all(entry)
    } else {
        std::fs::remove_file(entry).or_else(|err| {
            // A link to a folder, or a junction, is removed like a folder on Windows.
            if cfg!(windows) {
                std::fs::remove_dir(entry)
            } else {
                Err(err)
            }
        })
    }
}
