//! Starting AllClean with the computer, hidden in the tray (`--background`).
//!
//! The system is the only record of this choice: Windows keeps it as the "AllClean" value
//! under HKCU\Software\Microsoft\Windows\CurrentVersion\Run (the installer writes the same
//! value), Linux as an XDG autostart entry in ~/.config/autostart. The switch in Settings
//! reads it back from there, so it never says something the system doesn't do.
//!
//! On Windows, Task Manager (and AllClean's own startup page) turn a Run value off without
//! removing it, with a flag under Explorer\StartupApproved\Run. That flag counts too.

use std::io;
use std::path::{Path, PathBuf};

use crate::BACKGROUND_FLAG;

/// Whether this system can start AllClean on its own.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "linux"));

/// True when the system will start AllClean at the next sign-in.
pub fn is_enabled() -> bool {
    imp::is_enabled()
}

/// Asks the system to start this copy of AllClean at sign-in, or to stop doing so.
pub fn set_enabled(on: bool) -> io::Result<()> {
    if on {
        imp::enable(&program()?)
    } else {
        imp::disable()
    }
}

/// Whether Windows starts AllClean: the Run value is there, and Task Manager's
/// StartupApproved flag for it, if any, doesn't say off.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_starts(run_value: bool, approved: Option<&[u8]>) -> bool {
    run_value && allclean_engine::startup::windows::approved(approved)
}

/// The program to start. An AppImage runs from a temporary mount, so its own file is used.
fn program() -> io::Result<PathBuf> {
    let appimage = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && path.is_file());
    match appimage {
        Some(path) => Ok(path),
        None => std::env::current_exe(),
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::fs;

    const FILE_NAME: &str = "allclean.desktop";

    /// `$XDG_CONFIG_HOME/autostart/allclean.desktop`, or `~/.config/autostart/…`.
    fn entry_path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("autostart").join(FILE_NAME))
    }

    pub fn is_enabled() -> bool {
        entry_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .is_some_and(|text| entry_is_active(&text))
    }

    pub fn enable(program: &Path) -> io::Result<()> {
        let path = entry_path().ok_or_else(|| io::Error::other("no config folder"))?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, desktop_entry(program))
    }

    pub fn disable() -> io::Result<()> {
        let Some(path) = entry_path() else {
            return Ok(());
        };
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    /// An entry turned off by hand (Hidden, or GNOME's own switch) doesn't start anything.
    pub(super) fn entry_is_active(text: &str) -> bool {
        !text.lines().map(str::trim).any(|line| {
            line.eq_ignore_ascii_case("Hidden=true")
                || line.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
        })
    }

    pub(super) fn desktop_entry(program: &Path) -> String {
        let exec = exec_quote(&program.to_string_lossy());
        format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=AllClean\n\
             Comment=Starts AllClean in the tray\n\
             Exec={exec} {BACKGROUND_FLAG}\n\
             Icon=allclean\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        )
    }

    /// Quotes one argument for an Exec line, as the Desktop Entry spec asks: the quote,
    /// backtick, dollar and backslash are escaped inside quotes, the backslash once more
    /// for the string itself, and % is doubled.
    pub(super) fn exec_quote(arg: &str) -> String {
        let mut out = String::from("\"");
        for c in arg.chars() {
            match c {
                '"' | '`' | '$' => {
                    out.push_str("\\\\");
                    out.push(c);
                }
                '\\' => out.push_str("\\\\\\\\"),
                '%' => out.push_str("%%"),
                _ => out.push(c),
            }
        }
        out.push('"');
        out
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use allclean_engine::startup::windows::{approval_value, approved};
    use allclean_engine::winreg::{Key, Root, Value, View, set_binary};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_ANY, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    };

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const VALUE_NAME: &str = "AllClean";
    /// Where Task Manager keeps its on/off switch for each Run value of this user.
    const APPROVED_KEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    fn result(status: WIN32_ERROR) -> io::Result<()> {
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    }

    pub fn is_enabled() -> bool {
        windows_starts(has_run_value(), approved_bytes().as_deref())
    }

    /// Task Manager's flag for AllClean, when it has written one.
    fn approved_bytes() -> Option<Vec<u8>> {
        match Key::open(Root::CurrentUser, APPROVED_KEY, View::Default)?.value(VALUE_NAME)? {
            Value::Binary(bytes) => Some(bytes),
            _ => None,
        }
    }

    fn has_run_value() -> bool {
        let (key, value) = (wide(RUN_KEY), wide(VALUE_NAME));
        let mut size = 0u32;
        // SAFETY: both names end with 0; with no buffer the call only reports the size.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_ANY,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        status == ERROR_SUCCESS
    }

    pub fn enable(program: &Path) -> io::Result<()> {
        let (key, value) = (wide(RUN_KEY), wide(VALUE_NAME));
        let command = wide(&format!("\"{}\" {BACKGROUND_FLAG}", program.display()));
        let bytes = u32::try_from(command.len() * 2).map_err(io::Error::other)?;
        // SAFETY: the names end with 0 and `bytes` is the length of `command`, its 0 included.
        result(unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                bytes,
            )
        })?;
        // A value turned off in Task Manager stays off until its flag says on again.
        if !approved(approved_bytes().as_deref()) {
            let on = approval_value(true, std::time::SystemTime::now());
            set_binary(APPROVED_KEY, VALUE_NAME, &on)
                .map_err(|code| io::Error::from_raw_os_error(code as i32))?;
        }
        Ok(())
    }

    pub fn disable() -> io::Result<()> {
        let (key, value) = (wide(RUN_KEY), wide(VALUE_NAME));
        // SAFETY: both names end with 0.
        let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        result(status)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;

    pub fn is_enabled() -> bool {
        false
    }

    pub fn enable(_program: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    pub fn disable() -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod windows_tests {
    use super::windows_starts;

    #[test]
    fn a_run_value_turned_off_in_task_manager_does_not_start() {
        assert!(windows_starts(true, None));
        assert!(windows_starts(true, Some(&[2, 0, 0, 0])));
        assert!(!windows_starts(true, Some(&[3, 0, 0, 0, 1, 2, 3, 4])));
        assert!(!windows_starts(false, None));
        assert!(!windows_starts(false, Some(&[2])));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::imp::{desktop_entry, entry_is_active, exec_quote};
    use std::path::Path;

    #[test]
    fn the_entry_starts_this_program_in_the_background() {
        let entry = desktop_entry(Path::new("/opt/All Clean/AllClean.AppImage"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=\"/opt/All Clean/AllClean.AppImage\" --background\n"));
        assert!(entry_is_active(&entry));
    }

    #[test]
    fn exec_arguments_are_escaped() {
        assert_eq!(exec_quote("/usr/bin/allclean"), "\"/usr/bin/allclean\"");
        assert_eq!(exec_quote("/a$b"), "\"/a\\\\$b\"");
        assert_eq!(exec_quote("/a\\b"), "\"/a\\\\\\\\b\"");
        assert_eq!(exec_quote("/100%"), "\"/100%%\"");
    }

    #[test]
    fn entries_switched_off_by_hand_do_not_count() {
        assert!(!entry_is_active("[Desktop Entry]\nHidden=true\n"));
        assert!(!entry_is_active(
            "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"
        ));
    }
}
