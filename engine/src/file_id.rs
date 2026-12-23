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

/// Device and data id of a file whose blocks APFS may share with others (a "clone", as
/// Finder's Duplicate makes). Files with the same key are pure clones of each other:
/// removing one frees next to nothing while another stays. `None` where the system
/// doesn't tell.
pub fn clone_key(path: &std::path::Path) -> Option<(u64, u64)> {
    #[cfg(target_os = "macos")]
    {
        let dev = std::fs::symlink_metadata(path)
            .ok()
            .and_then(|m| device(&m))?;
        apfs::clone_id(path).map(|id| (dev, id))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

#[cfg(target_os = "macos")]
mod apfs {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    /// What `getattrlist` writes back: its length, which attributes it filled, then the id.
    #[repr(C)]
    struct Reply {
        length: u32,
        returned: libc::attribute_set_t,
        clone_id: [u8; 8],
    }

    /// The id of the file's data stream, shared by its pure clones.
    pub fn clone_id(path: &Path) -> Option<u64> {
        let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut request = libc::attrlist {
            bitmapcount: libc::ATTR_BIT_MAP_COUNT,
            reserved: 0,
            commonattr: libc::ATTR_CMN_RETURNED_ATTRS,
            volattr: 0,
            dirattr: 0,
            fileattr: 0,
            forkattr: libc::ATTR_CMNEXT_CLONEID,
        };
        let mut reply = std::mem::MaybeUninit::<Reply>::zeroed();
        // SAFETY: `c_path` is zero-ended, `request` asks only for the attributes `Reply` has
        // room for, and the buffer size passed is the size of `reply`.
        let status = unsafe {
            libc::getattrlist(
                c_path.as_ptr(),
                (&raw mut request).cast(),
                reply.as_mut_ptr().cast(),
                std::mem::size_of::<Reply>(),
                libc::FSOPT_NOFOLLOW | libc::FSOPT_ATTR_CMN_EXTENDED,
            )
        };
        if status != 0 {
            return None;
        }
        // SAFETY: zeroed first, so every byte is set even if the system wrote fewer.
        let reply = unsafe { reply.assume_init() };
        let filled = reply.length as usize >= std::mem::size_of::<Reply>();
        let has_id = reply.returned.forkattr & libc::ATTR_CMNEXT_CLONEID != 0;
        (filled && has_id).then(|| u64::from_ne_bytes(reply.clone_id))
    }
}
