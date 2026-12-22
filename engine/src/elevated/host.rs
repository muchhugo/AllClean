//! The real system behind [`super::helper::Host`]: the package and log tools on Linux,
//! the Windows Update service on Windows.

use std::path::{Path, PathBuf};

use super::helper::{Host, ServiceStop};

pub struct SystemHost;

/// Folders the system's own tools live in. `PATH` is never used: it comes from the person.
#[cfg(unix)]
const TOOL_DIRS: [&str; 4] = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];

impl Host for SystemHost {
    fn find_tool(&self, name: &str) -> Option<PathBuf> {
        find_tool(name)
    }

    fn run_tool(&self, tool: &Path, args: &[&str]) -> bool {
        std::process::Command::new(tool)
            .args(args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn stop_update_service(&self) -> ServiceStop {
        update_service::stop()
    }

    fn start_update_service(&self) {
        update_service::start();
    }
}

/// A tool from the system's folders that only the administrator can change.
#[cfg(unix)]
fn find_tool(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    if name.contains('/') {
        return None;
    }
    TOOL_DIRS.iter().map(|d| Path::new(d).join(name)).find(|p| {
        std::fs::metadata(p).is_ok_and(|m| {
            m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o111 != 0
        })
    })
}

#[cfg(not(unix))]
fn find_tool(_name: &str) -> Option<PathBuf> {
    None
}

#[cfg(windows)]
mod update_service {
    use super::ServiceStop;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
        SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS, SERVICE_START,
        SERVICE_STATUS, SERVICE_STOP, SERVICE_STOPPED, StartServiceW,
    };

    /// How long the service gets to stop before the cache is left alone.
    const STOP_WAIT: Duration = Duration::from_secs(30);

    /// The Windows Update service, closed when dropped.
    struct Service {
        manager: SC_HANDLE,
        service: SC_HANDLE,
    }

    impl Service {
        fn open() -> Option<Service> {
            let name: Vec<u16> = "wuauserv\0".encode_utf16().collect();
            // SAFETY: null machine and database mean this computer's active database.
            let manager =
                unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
            if manager.is_null() {
                return None;
            }
            let access = SERVICE_QUERY_STATUS | SERVICE_STOP | SERVICE_START;
            // SAFETY: `manager` is open and `name` ends with a NUL.
            let service = unsafe { OpenServiceW(manager, name.as_ptr(), access) };
            if service.is_null() {
                // SAFETY: `manager` is open and closed once here.
                unsafe { CloseServiceHandle(manager) };
                return None;
            }
            Some(Service { manager, service })
        }

        fn state(&self) -> Option<u32> {
            let mut status = SERVICE_STATUS::default();
            // SAFETY: the service is open and `status` is a valid place to write.
            let ok = unsafe { QueryServiceStatus(self.service, &mut status) };
            (ok != 0).then_some(status.dwCurrentState)
        }

        fn ask_to_stop(&self) {
            let mut status = SERVICE_STATUS::default();
            // SAFETY: as above.
            unsafe { ControlService(self.service, SERVICE_CONTROL_STOP, &mut status) };
        }

        fn start(&self) {
            // SAFETY: the service is open; no arguments are passed.
            unsafe { StartServiceW(self.service, 0, std::ptr::null()) };
        }
    }

    impl Drop for Service {
        fn drop(&mut self) {
            // SAFETY: both handles are open and closed once here.
            unsafe {
                CloseServiceHandle(self.service);
                CloseServiceHandle(self.manager);
            }
        }
    }

    pub fn stop() -> ServiceStop {
        let Some(service) = Service::open() else {
            return ServiceStop::Busy;
        };
        match service.state() {
            Some(SERVICE_STOPPED) => return ServiceStop::WasStopped,
            None => return ServiceStop::Busy,
            Some(_) => service.ask_to_stop(),
        }
        let started = Instant::now();
        while started.elapsed() < STOP_WAIT {
            if service.state() == Some(SERVICE_STOPPED) {
                return ServiceStop::StoppedNow;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        ServiceStop::Busy
    }

    pub fn start() {
        if let Some(service) = Service::open() {
            service.start();
        }
    }
}

#[cfg(not(windows))]
mod update_service {
    use super::ServiceStop;

    pub fn stop() -> ServiceStop {
        ServiceStop::Busy
    }

    pub fn start() {}
}
