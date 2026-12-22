//! Asking the system for an administrator: pkexec on Linux, the UAC prompt on Windows.
//! Both run this same program again, as administrator, in helper mode.

use std::path::{Path, PathBuf};

use super::HELPER_FLAG;
use super::helper::{EXIT_BAD_REQUEST, EXIT_OK};

/// Why the clean as administrator didn't happen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevationError {
    /// The person closed the password prompt, or the password was refused.
    Cancelled,
    /// This computer can't ask for an administrator (no pkexec, no password agent).
    Unavailable,
    /// The helper ran but didn't answer, or refused the request.
    Failed,
}

/// Runs the helper as administrator on a request file, waits for it and returns its
/// answer, unread. A seam, so the rest can be tested without a password prompt.
pub trait Elevator {
    fn run(&self, request: &Path) -> Result<Vec<u8>, ElevationError>;
}

/// The system's own prompt, running `program` (this app) in helper mode.
pub struct SystemElevator {
    pub program: PathBuf,
}

impl SystemElevator {
    /// This running program, as the system knows it.
    pub fn for_this_program() -> Option<SystemElevator> {
        let program = std::env::current_exe().ok()?;
        program.is_absolute().then_some(SystemElevator { program })
    }
}

/// What an exit code of the helper, or of pkexec around it, means.
#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
fn exit_meaning(code: Option<i32>, said: &str) -> Result<(), ElevationError> {
    match code {
        Some(EXIT_OK) => Ok(()),
        // pkexec: 126 when the prompt was closed, 127 when the password was refused or
        // nothing could ask for it.
        Some(126) => Err(ElevationError::Cancelled),
        Some(127) if said.contains("authentication agent") => Err(ElevationError::Unavailable),
        Some(127) => Err(ElevationError::Cancelled),
        Some(EXIT_BAD_REQUEST) | Some(_) | None => Err(ElevationError::Failed),
    }
}

#[cfg(target_os = "linux")]
impl Elevator for SystemElevator {
    fn run(&self, request: &Path) -> Result<Vec<u8>, ElevationError> {
        let Some(pkexec) = ["/usr/bin/pkexec", "/bin/pkexec"]
            .into_iter()
            .map(Path::new)
            .find(|p| p.is_file())
        else {
            return Err(ElevationError::Unavailable);
        };
        let output = std::process::Command::new(pkexec)
            .arg(&self.program)
            .arg(HELPER_FLAG)
            .arg(request)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .map_err(|_| ElevationError::Unavailable)?;
        let said = String::from_utf8_lossy(&output.stderr);
        exit_meaning(output.status.code(), &said).map(|()| output.stdout)
    }
}

#[cfg(windows)]
impl Elevator for SystemElevator {
    fn run(&self, request: &Path) -> Result<Vec<u8>, ElevationError> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError};
        use windows_sys::Win32::System::Threading::{
            GetExitCodeProcess, INFINITE, WaitForSingleObject,
        };
        use windows_sys::Win32::UI::Shell::{
            SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

        let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
        let verb = wide("runas".as_ref());
        let file = wide(self.program.as_os_str());
        // Paths on Windows can't hold a quote, so quoting is enough.
        let mut params = std::ffi::OsString::from(format!("{HELPER_FLAG} \""));
        params.push(request.as_os_str());
        params.push("\"");
        let params = wide(&params);
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: params.as_ptr(),
            nShow: SW_HIDE,
            ..Default::default()
        };
        // The shell may hand the prompt to COM: this worker thread starts it first, as
        // Microsoft asks for ShellExecuteEx.
        let _com = Com::start();
        // SAFETY: `info` and the strings it points to live until the call returns.
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            // SAFETY: reads this thread's last error, set by the call just above.
            let error = unsafe { GetLastError() };
            return Err(if error == ERROR_CANCELLED {
                ElevationError::Cancelled
            } else {
                ElevationError::Unavailable
            });
        }
        if info.hProcess.is_null() {
            return Err(ElevationError::Failed);
        }
        let mut code = 1u32;
        // SAFETY: `hProcess` is the helper's handle, ours to wait on and close once.
        let read = unsafe {
            WaitForSingleObject(info.hProcess, INFINITE);
            let read = GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
            read
        };
        if read == 0 {
            return Err(ElevationError::Failed);
        }
        exit_meaning(i32::try_from(code).ok(), "")?;
        let dir = request.parent().ok_or(ElevationError::Failed)?;
        super::request::read_answer_file(dir).map_err(|_| ElevationError::Failed)
    }
}

/// COM on this thread, for as long as it is held.
#[cfg(windows)]
struct Com {
    started: bool,
}

#[cfg(windows)]
impl Com {
    fn start() -> Com {
        use windows_sys::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
        };
        let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        // SAFETY: no reserved pointer; every success is matched by one CoUninitialize.
        let result = unsafe { CoInitializeEx(std::ptr::null(), flags) };
        Com {
            started: result >= 0,
        }
    }
}

#[cfg(windows)]
impl Drop for Com {
    fn drop(&mut self) {
        if self.started {
            // SAFETY: matches the successful CoInitializeEx in `start`, on the same thread.
            unsafe { windows_sys::Win32::System::Com::CoUninitialize() };
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
impl Elevator for SystemElevator {
    fn run(&self, _request: &Path) -> Result<Vec<u8>, ElevationError> {
        let _ = (&self.program, HELPER_FLAG);
        Err(ElevationError::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkexec_exit_codes_mean_what_they_say() {
        assert_eq!(exit_meaning(Some(0), ""), Ok(()));
        assert_eq!(exit_meaning(Some(126), ""), Err(ElevationError::Cancelled));
        assert_eq!(
            exit_meaning(
                Some(127),
                "Error executing command as another user: Not authorized"
            ),
            Err(ElevationError::Cancelled)
        );
        assert_eq!(
            exit_meaning(Some(127), "No authentication agent found."),
            Err(ElevationError::Unavailable)
        );
        assert_eq!(exit_meaning(Some(2), ""), Err(ElevationError::Failed));
        assert_eq!(exit_meaning(None, ""), Err(ElevationError::Failed));
    }
}
