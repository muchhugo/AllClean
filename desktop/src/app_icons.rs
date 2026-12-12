//! Pictures of the apps that own found items. The engine says where each one is: a `.png` or
//! `.svg` from the icon theme on Linux, an `app.ico` or the program's `.exe` on Windows. The
//! file is only ever read as a picture, off the UI thread, and kept per path while the app runs.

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

/// A picture read off the UI thread: file bytes for GPUI to decode, or pixels ready to draw.
enum Picture {
    Encoded(Arc<Image>),
    #[cfg_attr(not(windows), allow(dead_code))]
    Pixels(Arc<gpui::RenderImage>),
}

impl Picture {
    fn source(&self) -> ImageSource {
        match self {
            Picture::Encoded(image) => ImageSource::Image(image.clone()),
            Picture::Pixels(pixels) => ImageSource::Render(pixels.clone()),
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
        let paths: Vec<String> = self
            .items
            .iter()
            .filter_map(|i| i.app_icon.clone())
            .collect();
        self.load_icons(paths, cx);
    }

    /// Reads the pictures at `paths` that were not read yet, off the UI thread.
    pub(crate) fn load_icons(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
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
        #[cfg(windows)]
        "exe" => program::icon(path),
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

/// The icon inside a Windows program, read with the system's own icon reader. The program
/// is opened as data only: Windows maps its resources and never runs it.
#[cfg(windows)]
mod program {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;
    use std::sync::Arc;

    use gpui::RenderImage;

    use super::Picture;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW,
    };

    /// The size asked for, twice the size drawn, so the icon stays sharp on HiDPI screens.
    const SIDE: i32 = 64;
    /// Biggest icon accepted, in pixels per side.
    const MAX_SIDE: i32 = 256;
    /// Biggest program looked at. Only its resources are mapped, so this is generous.
    const MAX_PROGRAM_BYTES: u64 = 512 * 1024 * 1024;

    pub fn icon(path: &Path) -> Option<Picture> {
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > MAX_PROGRAM_BYTES {
            return None;
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut icon: HICON = null_mut();
        // SAFETY: `wide` ends with a zero and outlives the call; one icon handle is written.
        let found = unsafe {
            PrivateExtractIconsW(wide.as_ptr(), 0, SIDE, SIDE, &mut icon, null_mut(), 1, 0)
        };
        if found == 0 || found == u32::MAX || icon.is_null() {
            return None;
        }
        let pixels = icon_pixels(icon);
        // SAFETY: the handle came from PrivateExtractIconsW above and is not used again.
        unsafe { DestroyIcon(icon) };
        let (width, height, bgra) = pixels?;
        // GPUI keeps pixels as blue, green, red, alpha, which is what Windows gives.
        let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
        let frame = image::Frame::new(buffer);
        Some(Picture::Pixels(Arc::new(RenderImage::new(vec![frame]))))
    }

    /// An icon's pixels, top row first, four bytes each with straight alpha.
    fn icon_pixels(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
        // SAFETY: ICONINFO is plain data; GetIconInfo fills it for a valid icon handle.
        let mut info: ICONINFO = unsafe { zeroed() };
        if unsafe { GetIconInfo(icon, &mut info) } == 0 {
            return None;
        }
        let pixels = bitmap_pixels(info.hbmColor, info.hbmMask);
        // SAFETY: GetIconInfo hands over copies of both bitmaps; this frees them once.
        unsafe {
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask);
            }
        }
        pixels
    }

    fn bitmap_pixels(color: HBITMAP, mask: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
        // Black-and-white icons have no color bitmap; they are too old to be worth showing.
        if color.is_null() {
            return None;
        }
        // SAFETY: BITMAP is plain data, and GetObjectW writes at most its size.
        let mut bitmap: BITMAP = unsafe { zeroed() };
        let written = unsafe {
            GetObjectW(
                color,
                size_of::<BITMAP>() as i32,
                (&mut bitmap as *mut BITMAP).cast::<c_void>(),
            )
        };
        let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
        if written == 0 || !(1..=MAX_SIDE).contains(&width) || !(1..=MAX_SIDE).contains(&height) {
            return None;
        }
        // SAFETY: a memory device context for the screen, deleted below.
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return None;
        }
        let mut pixels = dib_pixels(dc, color, width, height);
        if let Some(pixels) = pixels.as_mut()
            && pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0)
        {
            // Older icons keep their see-through parts in the mask, not in an alpha channel.
            let mask = (!mask.is_null())
                .then(|| dib_pixels(dc, mask, width, height))
                .flatten();
            for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let clear = mask.as_ref().is_some_and(|m| m[index * 4] != 0);
                pixel[3] = if clear { 0 } else { 255 };
            }
        }
        // SAFETY: `dc` came from CreateCompatibleDC above and is not used again.
        unsafe { DeleteDC(dc) };
        pixels.map(|p| (width as u32, height as u32, p))
    }

    /// A bitmap's pixels as 32-bit color, top row first.
    fn dib_pixels(dc: HDC, bitmap: HBITMAP, width: i32, height: i32) -> Option<Vec<u8>> {
        // SAFETY: BITMAPINFO is plain data; the header below asks for 32-bit rows, top first.
        let mut info: BITMAPINFO = unsafe { zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..unsafe { zeroed() }
        };
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: `pixels` holds exactly `height` rows of `width` 32-bit pixels.
        let lines = unsafe {
            GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                pixels.as_mut_ptr().cast::<c_void>(),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        (lines == height).then_some(pixels)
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
