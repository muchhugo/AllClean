//! Icons and brand art compiled into the binary, served to GPUI by path.

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

macro_rules! files {
    ($($path:literal),* $(,)?) => {
        &[$(($path, include_bytes!(concat!("../assets/", $path)) as &[u8])),*]
    };
}

static FILES: &[(&str, &[u8])] = files![
    "brand/brush-bristles.svg",
    "brand/brush-handle.svg",
    "brand/scan-arc.svg",
    "brand/tile.svg",
    "icons/alert.svg",
    "icons/app-dashed.svg",
    "icons/archive.svg",
    "icons/arrow-down-circle.svg",
    "icons/check.svg",
    "icons/chevron-right.svg",
    "icons/copy.svg",
    "icons/disc.svg",
    "icons/eye-off.svg",
    "icons/file-large.svg",
    "icons/file-text.svg",
    "icons/file.svg",
    "icons/folder.svg",
    "icons/gauge.svg",
    "icons/git-branch.svg",
    "icons/globe.svg",
    "icons/hammer.svg",
    "icons/hard-drive.svg",
    "icons/history.svg",
    "icons/home.svg",
    "icons/image.svg",
    "icons/info.svg",
    "icons/layout-dashboard.svg",
    "icons/loader.svg",
    "icons/lock.svg",
    "icons/minus.svg",
    "icons/music.svg",
    "icons/package.svg",
    "icons/plus.svg",
    "icons/power.svg",
    "icons/recycle.svg",
    "icons/rotate-cw.svg",
    "icons/search.svg",
    "icons/settings.svg",
    "icons/shield.svg",
    "icons/sparkles.svg",
    "icons/square.svg",
    "icons/trash.svg",
    "icons/type.svg",
    "icons/user.svg",
    "icons/users.svg",
    "icons/video.svg",
    "icons/x.svg",
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::kit;

    #[test]
    fn every_icon_name_resolves() {
        for name in crate::ui::icons::ALL {
            assert!(
                Assets.load(name.path()).unwrap().is_some(),
                "{}",
                name.path()
            );
        }
    }

    #[test]
    fn brush_parts_resolve() {
        for part in [kit::BrushPart::Handle, kit::BrushPart::Bristles] {
            assert!(
                Assets.load(part.path()).unwrap().is_some(),
                "{}",
                part.path()
            );
        }
    }
}
