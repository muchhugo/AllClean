//! Small questions for the operating system: disk space, open apps, the UI font,
//! whether the window can be see-through and whether to keep animations still.

use std::path::Path;

use allclean_engine::RunningApps;
use gpui::WindowBackgroundAppearance;

/// Free and total bytes on the disk that holds `path`.
pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
    imp::disk_space(path)
}

/// Names of programs running now, so the scan can skip caches that are in use.
pub fn running_apps() -> RunningApps {
    RunningApps {
        bundle_ids: Vec::new(),
        names: imp::process_names(),
    }
}

/// The font the desktop uses for its own interface.
pub fn ui_font() -> String {
    imp::ui_font()
}

/// A fixed-width font for paths.
pub fn mono_font() -> String {
    imp::mono_font()
}

/// Windows 11 gets Mica; KDE on Wayland gets blur. Everywhere else stays solid,
/// because plain transparency with nothing behind it looks broken.
pub fn window_background() -> WindowBackgroundAppearance {
    imp::window_background()
}

/// True when the person turned animations off in the system settings.
pub fn reduce_motion() -> bool {
    imp::reduce_motion()
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::process::Command;

    pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: `c` is a valid C string and `stat` is a writable statvfs.
        if unsafe { libc::statvfs(c.as_ptr(), &mut stat) } != 0 {
            return None;
        }
        let block = stat.f_frsize as u64;
        Some((stat.f_bavail as u64 * block, stat.f_blocks as u64 * block))
    }

    pub fn process_names() -> Vec<String> {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .bytes()
                    .all(|b| b.is_ascii_digit())
            })
            .filter_map(|e| std::fs::read_to_string(e.path().join("comm")).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        names.sort();
        names.dedup();
        names
    }

    pub fn ui_font() -> String {
        font_for("sans-serif").unwrap_or_else(|| "Noto Sans".to_string())
    }

    pub fn mono_font() -> String {
        font_for("monospace").unwrap_or_else(|| "DejaVu Sans Mono".to_string())
    }

    /// fontconfig knows which font the desktop uses for a generic family.
    fn font_for(generic: &str) -> Option<String> {
        Command::new("fc-match")
            .args(["-f", "%{family[0]}", generic])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.len() < 100)
    }

    /// GNOME and desktops built on it keep the switch in GSettings. Elsewhere the
    /// question has no common answer, so animations stay on, gentle as they are.
    pub fn reduce_motion() -> bool {
        Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "false")
    }

    pub fn window_background() -> WindowBackgroundAppearance {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let kde = std::env::var("XDG_CURRENT_DESKTOP")
            .map(|d| d.to_uppercase().contains("KDE"))
            .unwrap_or(false);
        if wayland && kde {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    pub fn disk_space(path: &Path) -> Option<(u64, u64)> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let (mut free, mut total, mut _all_free) = (0u64, 0u64, 0u64);
        // SAFETY: `wide` ends with a 0 and the three outputs are valid u64s.
        let ok =
            unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut _all_free) };
        (ok != 0).then_some((free, total))
    }

    pub fn process_names() -> Vec<String> {
        let mut names = Vec::new();
        // SAFETY: plain Win32 snapshot walk; the handle is closed before returning.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return names;
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(snapshot, &mut entry) != 0;
            while more {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]);
                let name = exe.strip_suffix(".exe").unwrap_or(&exe).to_string();
                if !name.is_empty() {
                    names.push(name);
                }
                more = Process32NextW(snapshot, &mut entry) != 0;
            }
            CloseHandle(snapshot);
        }
        names.sort();
        names.dedup();
        names
    }

    pub fn ui_font() -> String {
        "Segoe UI".to_string()
    }

    pub fn mono_font() -> String {
        "Consolas".to_string()
    }

    /// "Show animations in Windows", under Accessibility > Visual effects.
    pub fn reduce_motion() -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut animate: windows_sys::core::BOOL = 1;
        // SAFETY: this question writes one BOOL to the pointer given.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animate as *mut windows_sys::core::BOOL).cast(),
                0,
            )
        };
        ok != 0 && animate == 0
    }

    pub fn window_background() -> WindowBackgroundAppearance {
        // Mica needs Windows 11 (build 22000); older systems stay solid.
        if windows_build() >= 22_000 {
            WindowBackgroundAppearance::MicaBackdrop
        } else {
            WindowBackgroundAppearance::Opaque
        }
    }

    fn windows_build() -> u32 {
        use windows_sys::Win32::System::Registry::{
            HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
        };
        let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
            .encode_utf16()
            .collect();
        let value: Vec<u16> = "CurrentBuildNumber\0".encode_utf16().collect();
        let mut buffer = [0u16; 16];
        let mut size = (buffer.len() * 2) as u32;
        // SAFETY: both names end with 0 and `size` is the buffer's length in bytes.
        let status = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if status != 0 {
            return 0;
        }
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len])
            .parse()
            .unwrap_or(0)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    pub fn disk_space(_path: &Path) -> Option<(u64, u64)> {
        None
    }

    pub fn process_names() -> Vec<String> {
        Vec::new()
    }

    pub fn ui_font() -> String {
        ".SystemUIFont".to_string()
    }

    pub fn mono_font() -> String {
        "Menlo".to_string()
    }

    pub fn window_background() -> WindowBackgroundAppearance {
        WindowBackgroundAppearance::Opaque
    }

    pub fn reduce_motion() -> bool {
        false
    }
}
