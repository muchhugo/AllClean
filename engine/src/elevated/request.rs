//! The request the app writes for the administrator helper, and the helper's answer.
//!
//! The helper runs as administrator, so it trusts nothing in the request: the file must sit
//! in a private folder the app made, belong to the person who asked, and stay small. What it
//! names is only ever a wish, checked against [`super::allow::AllowList`] path by path.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Rule;

/// The private folders the app makes for a request start with this.
pub const DIR_PREFIX: &str = "allclean-elevated-";
pub const REQUEST_NAME: &str = "request.json";
pub const RESULT_NAME: &str = "result.json";
const VERSION: u32 = 1;
/// Requests and answers are a few hundred bytes; anything far bigger isn't ours.
pub(crate) const MAX_FILE_BYTES: u64 = 64 * 1024;
const MAX_PLACES: usize = 16;
const MAX_RULES: usize = 2000;

/// What the app asks the helper to clean.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub version: u32,
    /// Places from the allow-list, as the scan listed them.
    pub places: Vec<String>,
    /// The person's "never delete" list. It can only keep more, never allow more.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// The person's home folder, for rules written with `~`.
    #[serde(default)]
    pub home: Option<String>,
}

impl Request {
    pub fn new(places: Vec<String>, rules: Vec<Rule>, home: Option<String>) -> Request {
        Request {
            version: VERSION,
            places,
            rules,
            home,
        }
    }
}

/// What the helper did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Outcome {
    /// Places cleaned, each with the bytes that really went.
    pub done: Vec<String>,
    pub freed: BTreeMap<String, u64>,
    /// Places that could not be cleaned (a tool failed, nothing could go).
    pub failed: Vec<String>,
    /// Places the helper would not touch: not on its list, a link, or protected.
    pub refused: Vec<String>,
    /// The Windows Update download cache was left alone: its service would not stop.
    pub update_service_busy: bool,
}

/// Why a request file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum RequestError {
    Empty,
    TooBig,
    NotUtf8,
    Malformed(String),
    Version(u32),
    NoPlaces,
    TooMany,
    /// The file or its folder is not the private one the app makes.
    NotPrivate(&'static str),
    Unreadable(io::ErrorKind),
}

impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Reads a request from its bytes, refusing anything that isn't exactly the app's format.
pub fn parse_request(bytes: &[u8]) -> Result<Request, RequestError> {
    if bytes.is_empty() {
        return Err(RequestError::Empty);
    }
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(RequestError::TooBig);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| RequestError::NotUtf8)?;
    let request: Request =
        serde_json::from_str(text).map_err(|e| RequestError::Malformed(e.to_string()))?;
    if request.version != VERSION {
        return Err(RequestError::Version(request.version));
    }
    if request.places.is_empty() {
        return Err(RequestError::NoPlaces);
    }
    if request.places.len() > MAX_PLACES || request.rules.len() > MAX_RULES {
        return Err(RequestError::TooMany);
    }
    Ok(request)
}

/// The bytes of the request at `path`, after checking it is the app's own: a file named
/// [`REQUEST_NAME`], not a link, in a folder named [`DIR_PREFIX`]… that is not a link
/// either. On Unix the folder must be closed to everyone else, and both must belong to
/// `owner`, the person who asked for the clean.
pub fn read_request_file(path: &Path, owner: Option<u32>) -> Result<Vec<u8>, RequestError> {
    let dir = private_dir_of(path)?;
    let dir_meta =
        std::fs::symlink_metadata(&dir).map_err(|e| RequestError::Unreadable(e.kind()))?;
    if super::allow::is_link(&dir_meta) || !dir_meta.is_dir() {
        return Err(RequestError::NotPrivate("folder"));
    }
    check_private_dir(&dir_meta, owner)?;
    let mut file = open_no_follow(path).map_err(|e| RequestError::Unreadable(e.kind()))?;
    let meta = file
        .metadata()
        .map_err(|e| RequestError::Unreadable(e.kind()))?;
    if !meta.is_file() || super::allow::is_link(&meta) {
        return Err(RequestError::NotPrivate("file"));
    }
    check_owner(&meta, owner)?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(RequestError::TooBig);
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| RequestError::Unreadable(e.kind()))?;
    Ok(bytes)
}

/// The private folder a request path must sit in, from its text alone.
fn private_dir_of(path: &Path) -> Result<PathBuf, RequestError> {
    if !path.is_absolute() || path.file_name().is_none_or(|n| n != REQUEST_NAME) {
        return Err(RequestError::NotPrivate("name"));
    }
    if path.components().any(|c| {
        matches!(
            c,
            std::path::Component::ParentDir | std::path::Component::CurDir
        )
    }) {
        return Err(RequestError::NotPrivate("name"));
    }
    let dir = path.parent().ok_or(RequestError::NotPrivate("name"))?;
    let named_ours = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(DIR_PREFIX));
    if !named_ours {
        return Err(RequestError::NotPrivate("name"));
    }
    Ok(dir.to_path_buf())
}

#[cfg(unix)]
fn check_private_dir(meta: &std::fs::Metadata, owner: Option<u32>) -> Result<(), RequestError> {
    use std::os::unix::fs::MetadataExt;
    if meta.mode() & 0o077 != 0 {
        return Err(RequestError::NotPrivate("folder permissions"));
    }
    check_owner(meta, owner)
}

#[cfg(not(unix))]
fn check_private_dir(_meta: &std::fs::Metadata, _owner: Option<u32>) -> Result<(), RequestError> {
    // The person's temporary folder, where the app makes it, is closed to other users.
    Ok(())
}

#[cfg(unix)]
fn check_owner(meta: &std::fs::Metadata, owner: Option<u32>) -> Result<(), RequestError> {
    use std::os::unix::fs::MetadataExt;
    match owner {
        Some(uid) if meta.uid() == uid => Ok(()),
        _ => Err(RequestError::NotPrivate("owner")),
    }
}

#[cfg(not(unix))]
fn check_owner(_meta: &std::fs::Metadata, _owner: Option<u32>) -> Result<(), RequestError> {
    Ok(())
}

/// Opens a file without following a link at its last step.
fn open_no_follow(path: &Path) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    options.open(path)
}

/// Writes the helper's answer next to the request, as a new file only: never over
/// something already there, and never through a link.
pub fn write_outcome(dir: &Path, outcome: &Outcome) -> io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // The app reads it back as the person, who doesn't own it then.
        options.mode(0o644).custom_flags(libc::O_NOFOLLOW);
    }
    let mut file = options.open(dir.join(RESULT_NAME))?;
    let text = serde_json::to_vec(outcome).map_err(io::Error::other)?;
    file.write_all(&text)
}

/// Reads the helper's answer, as untrusted as the request.
pub fn read_outcome(dir: &Path) -> io::Result<Outcome> {
    let mut file = open_no_follow(&dir.join(RESULT_NAME))?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("not a file"));
    }
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::other("too big"));
    }
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}
