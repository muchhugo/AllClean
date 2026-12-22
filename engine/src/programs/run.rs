//! Starting an uninstaller and waiting for it to end.

/// What a finished command said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Output {
    pub success: bool,
    pub stdout: String,
}

/// Runs programs on Linux: the system, or a test. Gives None when the program could not be
/// started at all (not installed).
pub(crate) trait Runner {
    fn run(&self, program: &str, args: &[&str]) -> Option<Output>;
}

/// The system's programs, found on `PATH`, with no shell and nothing to read from the
/// keyboard. Messages come in English, so they read the same everywhere.
pub(crate) struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Option<Output> {
        let output = std::process::Command::new(program)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .output()
            .ok()?;
        Some(Output {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        })
    }
}

/// Starts a Windows uninstaller and waits for it. ShellExecuteEx is used rather than
/// CreateProcess because an uninstaller that needs an administrator must show the UAC
/// prompt; it starts the `.exe` itself, never through `cmd.exe`, and gives it the rest
/// of the line as its arguments.
#[cfg(windows)]
pub(crate) fn windows(
    launch: &super::command::Launch,
    env: &dyn Fn(&str) -> Option<String>,
) -> super::UninstallResult {
    use super::command::Launch;
    use super::{UninstallOutcome, UninstallResult};

    let (file, params) = match launch {
        Launch::Program { path, args } => (std::path::PathBuf::from(path), args.clone()),
        Launch::Msi { product } => {
            let system = env("SystemRoot").unwrap_or_else(|| r"C:\Windows".to_string());
            (
                std::path::Path::new(&system).join(r"System32\msiexec.exe"),
                format!("/x {product}"),
            )
        }
    };
    if !file.is_file() {
        return UninstallResult {
            outcome: UninstallOutcome::Failed,
            ..UninstallResult::default()
        };
    }
    match shell::start_and_wait(&file, &params) {
        Ok(code) => UninstallResult {
            outcome: UninstallOutcome::Finished,
            exit_code: code.map(|c| c as i32),
            ..UninstallResult::default()
        },
        Err(shell::StartError::Cancelled) => UninstallResult {
            outcome: UninstallOutcome::Cancelled,
            ..UninstallResult::default()
        },
        Err(shell::StartError::Failed) => UninstallResult {
            outcome: UninstallOutcome::Failed,
            ..UninstallResult::default()
        },
    }
}

#[cfg(windows)]
mod shell {
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, INFINITE, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    use crate::winreg::wide;

    pub enum StartError {
        /// The person said no to the administrator prompt.
        Cancelled,
        Failed,
    }

    /// Starts `file` with `params` and waits until it ends. Gives its exit code.
    pub fn start_and_wait(file: &Path, params: &str) -> Result<Option<u32>, StartError> {
        let file = wide(&file.to_string_lossy());
        let params = wide(params);
        let open = wide("open");
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: open.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: params.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        // SAFETY: every string is zero-ended and lives until the call returns; `info` is
        // a valid, sized SHELLEXECUTEINFOW.
        if unsafe { ShellExecuteExW(&mut info) } == 0 {
            // SAFETY: reads the calling thread's last error.
            let error = unsafe { GetLastError() };
            return Err(if error == ERROR_CANCELLED {
                StartError::Cancelled
            } else {
                StartError::Failed
            });
        }
        let process = info.hProcess;
        if process.is_null() {
            return Ok(None);
        }
        let mut code = 0u32;
        // SAFETY: `process` is the handle ShellExecuteExW gave, closed only here.
        let read = unsafe {
            WaitForSingleObject(process, INFINITE);
            let read = GetExitCodeProcess(process, &mut code);
            CloseHandle(process);
            read
        };
        Ok((read != 0).then_some(code))
    }
}
