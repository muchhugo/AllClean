//! Pictures of the apps that own found items. The engine says where each one is: a `.png` or
//! `.svg` from the icon theme on Linux, an `app.ico` on Windows. The file is only ever read as
//! a picture, off the UI thread, and kept per path while the app runs.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use gpui::{Context, Image, ImageFormat, ImageSource};

use crate::app::Root;

/// Biggest picture file read. Icons are small; anything bigger is not one.
const MAX_PICTURE_BYTES: u64 = 4 * 1024 * 1024;

/// The pictures asked for so far, by the path the engine gave.
#[derive(Default)]
pub struct AppIcons {
    slots: HashMap<String, Slot>,
}

enum Slot {
    Loading,
    Ready(Picture),
    Missing,
}

/// A picture read off the UI thread, for GPUI to decode when it is drawn.
enum Picture {
    Encoded(Arc<Image>),
}

impl Picture {
    fn source(&self) -> ImageSource {
        match self {
            Picture::Encoded(image) => ImageSource::Image(image.clone()),
        }
    }
}

impl AppIcons {
    /// The picture at `path`, once it has been read.
    pub fn get(&self, path: &str) -> Option<ImageSource> {
        match self.slots.get(path) {
            Some(Slot::Ready(picture)) => Some(picture.source()),
            Some(Slot::Loading | Slot::Missing) | None => None,
        }
    }

    /// The paths not asked for before, now marked as loading.
    fn claim(&mut self, paths: impl IntoIterator<Item = String>) -> Vec<String> {
        let mut wanted = Vec::new();
        for path in paths {
            if !self.slots.contains_key(&path) {
                self.slots.insert(path.clone(), Slot::Loading);
                wanted.push(path);
            }
        }
        wanted
    }

    fn finish(&mut self, path: String, picture: Option<Picture>) {
        let slot = picture.map_or(Slot::Missing, Slot::Ready);
        self.slots.insert(path, slot);
    }
}

impl Root {
    /// Reads the pictures of the apps behind the items found, the ones not read yet.
    pub fn load_app_icons(&mut self, cx: &mut Context<Self>) {
        let paths = self.items.iter().filter_map(|i| i.app_icon.clone());
        let wanted = self.app_icons.claim(paths);
        if wanted.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    wanted
                        .into_iter()
                        .map(|path| {
                            let picture = read(Path::new(&path));
                            (path, picture)
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            this.update(cx, |this, cx| {
                for (path, picture) in loaded {
                    this.app_icons.finish(path, picture);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// The picture at `path`, if it is a kind of picture this app reads and it looks like one.
fn read(path: &Path) -> Option<Picture> {
    if !path.is_absolute() {
        return None;
    }
    let extension = path.extension()?.to_string_lossy().to_lowercase();
    match extension.as_str() {
        "png" => picture(path, ImageFormat::Png),
        "svg" => picture(path, ImageFormat::Svg),
        "ico" => picture(path, ImageFormat::Ico),
        _ => None,
    }
}

/// Reads a small picture file whole, for GPUI to decode when it is drawn.
fn picture(path: &Path, format: ImageFormat) -> Option<Picture> {
    let bytes = read_small_file(path, MAX_PICTURE_BYTES)?;
    looks_like(format, &bytes).then(|| Picture::Encoded(Arc::new(Image::from_bytes(format, bytes))))
}

/// A regular file of at most `limit` bytes, read whole. Anything else, such as a folder,
/// a pipe or a file that grew past the limit, gives `None`.
fn read_small_file(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let metadata = std::fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > limit {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Checks the first bytes, so a file named like a picture but holding something else is skipped.
fn looks_like(format: ImageFormat, bytes: &[u8]) -> bool {
    match format {
        ImageFormat::Png => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        ImageFormat::Ico => bytes.starts_with(&[0, 0, 1, 0]),
        ImageFormat::Svg => {
            let head = &bytes[..bytes.len().min(4096)];
            String::from_utf8_lossy(head)
                .to_lowercase()
                .contains("<svg")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("allclean-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn reads_pictures_that_look_like_their_name() {
        let png = temp_file("app.png", b"\x89PNG\r\n\x1a\nrest");
        assert!(read(&png).is_some());
        let svg = temp_file(
            "app.svg",
            b"<?xml version=\"1.0\"?><svg viewBox=\"0 0 1 1\"/>",
        );
        assert!(read(&svg).is_some());
        let ico = temp_file("app.ico", &[0, 0, 1, 0, 1, 0]);
        assert!(read(&ico).is_some());
    }

    #[test]
    fn skips_what_is_not_a_picture() {
        let fake = temp_file("fake.png", b"#!/bin/sh\necho hi\n");
        assert!(read(&fake).is_none());
        let script = temp_file("run.sh", b"\x89PNG\r\n\x1a\n");
        assert!(read(&script).is_none());
        assert!(read(Path::new("relative/app.png")).is_none());
        assert!(read(&std::env::temp_dir()).is_none());
    }

    #[test]
    fn skips_pictures_too_big_to_be_icons() {
        let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
        bytes.resize(MAX_PICTURE_BYTES as usize + 1, 0);
        let big = temp_file("big.png", &bytes);
        assert!(read(&big).is_none());
    }

    #[test]
    fn asks_for_each_path_once() {
        let mut icons = AppIcons::default();
        let first = icons.claim(["/a.png".to_string(), "/b.png".to_string()]);
        assert_eq!(first.len(), 2);
        let again = icons.claim(["/a.png".to_string(), "/c.png".to_string()]);
        assert_eq!(again, vec!["/c.png".to_string()]);
        icons.finish("/a.png".into(), None);
        assert!(icons.get("/a.png").is_none());
    }
}
