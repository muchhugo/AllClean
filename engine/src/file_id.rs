//! Which disk a file is on and whether two paths are the same file, where the system says so.

use std::fs::Metadata;

/// The device the entry lives on (Unix). `None` where the system doesn't tell.
pub fn device(meta: &Metadata) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some(meta.dev())
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

/// Device and inode of a file that has more than one name (a hard link), so the same
/// data is counted once. `None` for a file with a single name, or where the system doesn't tell.
pub fn hard_link_key(meta: &Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}
