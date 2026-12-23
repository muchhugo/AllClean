//! AllClean's engine.
//!
//! Everything that decides what can be cleaned lives here: the list of known
//! places, the scan, the "never delete" rules and moving things to the Trash.
//! The Mac app (SwiftUI) only draws the screens and calls into this crate
//! through the C functions in [`ffi`]. A Windows or Linux interface can call
//! the same functions later.
//!
//! The scan only reads. The functions that change the disk are [`move_to_trash`]
//! (which deletes for good only when the person chose it), [`empty_trashes`],
//! [`set_startup`] (which only turns a startup item on or off, never deletes it),
//! [`delete_branches`] (which only asks git to delete branches that are merged),
//! [`uninstall_program`] (which starts a Windows or Linux program's own uninstaller, or
//! moves an AppImage like any cleaned item), and [`empty_from_trash`] and [`put_back`]
//! (which touch only what one cleanup moved to the Trash).

pub mod apps;
pub mod catalog;
pub mod disk_map;
pub mod duplicates;
pub mod elevated;
pub mod ffi;
pub mod file_id;
pub mod fsutil;
pub mod git;
pub mod guard;
pub mod l10n;
pub mod large_files;
pub mod linux_tools;
pub mod model;
pub mod options;
pub mod privacy;
pub mod programs;
pub mod receipts;
pub mod review;
pub mod scan_root;
pub mod scanner;
pub mod space_watch;
pub mod sweep;
pub mod trash_ops;
pub mod uninstaller;
pub mod volumes;

pub mod branches;
pub mod orphans;
pub mod startup;
pub mod trashes;
#[cfg(windows)]
pub mod winreg;

pub use branches::{delete_branches, list_branches};
pub use disk_map::{disk_map, disk_map_cancellable};
pub use duplicates::{find_duplicates, find_duplicates_cancellable};
pub use l10n::Lang;
pub use large_files::find_large_files;
pub use model::*;
pub use programs::{list_programs, program_leftovers, uninstall_program};
pub use receipts::{empty_from_trash, put_back};
pub use review::{review_findings, review_summary};
pub use scanner::{has_full_disk_access, scan, scan_cancellable};
pub use startup::{list_startup, set_startup};
pub use trash_ops::move_to_trash;
pub use trashes::{empty_trashes, list_trashes};
pub use uninstaller::list_apps;
pub use volumes::list_volumes;
