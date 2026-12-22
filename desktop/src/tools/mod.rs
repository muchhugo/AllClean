//! State and actions of the tool pages. Each tool keeps its own state in `Root` and runs
//! its disk work on a worker thread through `Root::run`, like the scan.

pub mod admin_clean;
pub mod branches;
pub mod deep_scan;
pub mod disk_map;
pub mod duplicates;
pub mod failures;
pub mod freeable;
pub mod large_files;
pub mod places;
pub mod receipt;
pub mod startup;
pub mod trashes;
pub mod uninstaller;
