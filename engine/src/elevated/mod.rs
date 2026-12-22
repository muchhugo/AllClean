//! Cleaning the system places only an administrator can change, with one password prompt
//! per clean: Windows' and Linux's update and package caches, crash dumps and logs.
//!
//! The app (running as the person) writes the places it wants cleaned to a file in a
//! private folder, then asks the system to run this same program as administrator with
//! [`HELPER_FLAG`] and that file. The helper trusts nothing in it: each place must be on
//! the [`AllowList`] written into the program, it is checked again on disk, links are
//! never followed, and package caches go through the system's own tool where there is one.
//! The helper hands back what it did: on Linux through pkexec's standard output, on
//! Windows in a new file next to the request.
//!
//! Nothing here runs on a Mac: its app lists only what it may move.

mod allow;
mod helper;
mod host;
mod launch;
mod request;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub use allow::{Action, AllowList, Place, Refusal};
pub use helper::{Host, ServiceStop};
pub use launch::{ElevationError, Elevator, SystemElevator};
pub use request::{Outcome, Request, RequestError, parse_outcome, parse_request};

use crate::model::Rule;

/// The argument that starts this program as the administrator helper.
pub const HELPER_FLAG: &str = "--elevated-clean";

/// When this program was started as the helper (`<program> --elevated-clean <file>`), runs
/// it and returns the exit code; otherwise `None`, and the program starts as usual.
pub fn helper_from_args(mut args: impl Iterator<Item = OsString>) -> Option<i32> {
    let _program = args.next();
    if args.next()? != HELPER_FLAG {
        return None;
    }
    let (Some(file), None) = (args.next(), args.next()) else {
        return Some(helper::EXIT_BAD_REQUEST);
    };
    let path = Path::new(&file);
    let answer = helper::answer(
        path,
        person_who_asked(),
        &AllowList::for_this_system(),
        &host::SystemHost,
    );
    Some(match answer {
        Ok((outcome, _held)) => match deliver(path, &outcome) {
            Ok(()) => helper::EXIT_OK,
            Err(_) => helper::EXIT_NO_ANSWER,
        },
        Err(_) => helper::EXIT_BAD_REQUEST,
    })
}

/// Hands the answer back to the app. pkexec passes standard output through, so on Linux
/// the helper never writes into the person's folders. The UAC prompt doesn't, so on Windows
/// it goes in a new file next to the request, in the folder held since the request was read.
fn deliver(request: &Path, outcome: &Outcome) -> io::Result<()> {
    if cfg!(windows) {
        let dir = request
            .parent()
            .ok_or_else(|| io::Error::other("no folder"))?;
        request::write_outcome(dir, outcome)
    } else {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        serde_json::to_writer(&mut out, outcome).map_err(io::Error::other)?;
        out.flush()
    }
}

/// The person the helper works for: pkexec says who asked; otherwise whoever runs it.
#[cfg(unix)]
fn person_who_asked() -> Option<u32> {
    let from_pkexec = std::env::var("PKEXEC_UID")
        .ok()
        .and_then(|v| v.parse::<u32>().ok());
    // SAFETY: getuid has no preconditions and cannot fail.
    Some(from_pkexec.unwrap_or_else(|| unsafe { libc::getuid() }))
}

#[cfg(not(unix))]
fn person_who_asked() -> Option<u32> {
    None
}

/// True when `path` is one of the system places a clean as administrator can take, by its
/// text alone (nothing is read from disk, so it is cheap to call while drawing).
pub fn is_admin_place(path: &str) -> bool {
    static LIST: OnceLock<AllowList> = OnceLock::new();
    LIST.get_or_init(AllowList::for_this_system)
        .names_a_place(path)
}

/// Cleans `places` as administrator, with one prompt. Places not on the allow-list are
/// not even sent: they come back as refused. On [`ElevationError::Cancelled`] nothing
/// was cleaned.
pub fn clean(
    places: &[String],
    rules: &[Rule],
    elevator: &dyn Elevator,
) -> Result<Outcome, ElevationError> {
    let home = crate::fsutil::home();
    clean_with(
        &AllowList::for_this_system(),
        places,
        rules,
        &home,
        &std::env::temp_dir(),
        elevator,
    )
}

/// [`clean`], with the allow-list, home folder and temporary folder given.
pub fn clean_with(
    allow: &AllowList,
    places: &[String],
    rules: &[Rule],
    home: &Path,
    temp: &Path,
    elevator: &dyn Elevator,
) -> Result<Outcome, ElevationError> {
    // By the text alone: the person may not even be able to look inside these places.
    // The helper checks them on disk as administrator.
    let (wanted, refused): (Vec<String>, Vec<String>) =
        places.iter().cloned().partition(|p| allow.names_a_place(p));
    if wanted.is_empty() {
        return Ok(Outcome {
            refused,
            ..Outcome::default()
        });
    }
    let request = Request::new(wanted, rules.to_vec(), crate::fsutil::utf8_path(home));
    let dir = make_private_dir(temp).map_err(|_| ElevationError::Failed)?;
    let answer = write_request(&dir, &request)
        .map_err(|_| ElevationError::Failed)
        .and_then(|file| elevator.run(&file))
        .and_then(|bytes| request::parse_outcome(&bytes).map_err(|_| ElevationError::Failed));
    let _ = std::fs::remove_dir_all(&dir);
    let mut outcome = answer?;
    // The helper answers only for what it was sent.
    let sent = |p: &String| request.places.contains(p);
    outcome.done.retain(sent);
    outcome.failed.retain(sent);
    outcome.refused.retain(sent);
    outcome.freed.retain(|p, _| sent(p));
    outcome.refused.extend(refused);
    Ok(outcome)
}

/// A new folder only this person can open, in `temp`.
fn make_private_dir(temp: &Path) -> io::Result<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = temp.join(format!(
        "{}{}-{nanos}",
        request::DIR_PREFIX,
        std::process::id()
    ));
    #[allow(unused_mut)]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    // Fails if something is already there, so the folder is always the one made here.
    builder.create(&dir)?;
    Ok(dir)
}

fn write_request(dir: &Path, request: &Request) -> io::Result<PathBuf> {
    use std::io::Write;
    let path = dir.join(request::REQUEST_NAME);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path)?;
    file.write_all(&serde_json::to_vec(request).map_err(io::Error::other)?)?;
    Ok(path)
}

#[cfg(test)]
mod tests;
