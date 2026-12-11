//! Design values from design/tokens.json, the same file the Mac app uses.

/// A color for light mode and one for dark mode.
#[derive(Clone, Copy)]
pub struct Pair {
    pub light: u32,
    pub dark: u32,
}

// The file is shared with the Mac app, so not every value is used here.
#[allow(dead_code)]
mod generated {
    use super::Pair;
    include!(concat!(env!("OUT_DIR"), "/tokens.rs"));
}
pub use generated::*;
