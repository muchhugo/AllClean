//! One AllClean at a time. A second launch asks the copy already running to show its
//! window, then ends: two copies would show two tray icons, could clean at the same time
//! and would both write the settings.
//!
//! Linux keeps a lock file and a Unix socket in the user's runtime folder, which only they
//! can open. Windows uses a named mutex and a named event in the session's own namespace.
//! Neither opens a network port.

use std::sync::mpsc::{self, Receiver};

/// How this launch goes on.
pub enum Launch {
    /// The first copy. It keeps `claim` for as long as it runs; `requests` gets one
    /// message each time a later launch asks for the window.
    First {
        claim: Claim,
        requests: Receiver<()>,
    },
    /// Another copy is running and was asked to show its window, unless this launch
    /// came with the computer and stays in the background.
    AlreadyRunning,
}

/// This copy's hold on the session. Letting it go lets another copy start.
pub struct Claim {
    _held: Option<imp::Claim>,
}

/// Claims this session for this copy, or hands over to the one already running.
/// `show` is false for a launch with the computer, which must not open a window.
pub fn claim(show: bool) -> Launch {
    let (sender, requests) = mpsc::channel();
    match imp::claim(show, sender) {
        Ok(Some(claim)) => Launch::First {
            claim: Claim { _held: Some(claim) },
            requests,
        },
        Ok(None) => Launch::AlreadyRunning,
        Err(error) => {
            // Better two copies than none: run, just without hearing later launches.
            crate::log::line(&format!("could not check for another copy: {error}"));
            Launch::First {
                claim: Claim { _held: None },
                requests,
            }
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::fs::{self, File, OpenOptions, TryLockError};
    use std::io::{self, Read, Write};
    use std::os::unix::fs::DirBuilderExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::Sender;
    use std::thread;
    use std::time::Duration;

    const SHOW: &[u8] = b"show\n";
    /// How long a later launch keeps trying while the first copy is still starting up.
    const CONNECT_TRIES: u32 = 20;
    const CONNECT_PAUSE: Duration = Duration::from_millis(100);
    const READ_TIMEOUT: Duration = Duration::from_secs(1);

    /// Held for as long as this copy runs: the lock goes with the process.
    pub struct Claim {
        _lock: File,
        socket: PathBuf,
    }

    impl Drop for Claim {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.socket);
        }
    }

    pub fn claim(show: bool, requests: Sender<()>) -> io::Result<Option<Claim>> {
        let dir = folder().ok_or_else(|| io::Error::other("no runtime or cache folder"))?;
        claim_in(&dir, show, requests)
    }

    /// `$XDG_RUNTIME_DIR/allclean`, private to the user and emptied at logout; the cache
    /// folder where a system has no runtime folder.
    fn folder() -> Option<PathBuf> {
        dirs::runtime_dir()
            .map(|dir| dir.join("allclean"))
            .or_else(|| dirs::cache_dir().map(|dir| dir.join("AllClean")))
    }

    pub(super) fn claim_in(
        dir: &Path,
        show: bool,
        requests: Sender<()>,
    ) -> io::Result<Option<Claim>> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("instance.lock"))?;
        let socket = dir.join("instance.sock");
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                if show {
                    ask_to_show(&socket);
                }
                return Ok(None);
            }
            Err(TryLockError::Error(error)) => return Err(error),
        }
        // The lock is ours, so a socket left there belongs to a copy that is gone.
        let _ = fs::remove_file(&socket);
        match UnixListener::bind(&socket) {
            Ok(listener) => {
                thread::Builder::new()
                    .name("instance".into())
                    .spawn(move || serve(listener, requests))?;
            }
            Err(error) => crate::log::line(&format!("could not listen for launches: {error}")),
        }
        Ok(Some(Claim {
            _lock: lock,
            socket,
        }))
    }

    /// Passes each "show" on to the app, until the app stops listening.
    fn serve(listener: UnixListener, requests: Sender<()>) {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
            let mut message = [0u8; SHOW.len()];
            if stream.read_exact(&mut message).is_ok()
                && message == SHOW
                && requests.send(()).is_err()
            {
                return;
            }
        }
    }

    /// Tells the running copy to show its window. It may be starting up still, so this
    /// tries for a short while.
    fn ask_to_show(socket: &Path) {
        for _ in 0..CONNECT_TRIES {
            if let Ok(mut stream) = UnixStream::connect(socket) {
                let _ = stream.write_all(SHOW);
                return;
            }
            thread::sleep(CONNECT_PAUSE);
        }
        crate::log::line("another copy is running but did not answer");
    }
}

#[cfg(windows)]
mod imp {
    use std::io;
    use std::sync::mpsc::Sender;
    use std::thread;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
        WaitForSingleObject,
    };

    /// "Local\" keeps both names to this sign-in session.
    const MUTEX_NAME: &str = "Local\\AllClean.Instance";
    const EVENT_NAME: &str = "Local\\AllClean.Show";
    const OPEN_TRIES: u32 = 20;
    const OPEN_PAUSE: Duration = Duration::from_millis(100);

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Held for as long as this copy runs. Windows frees both names when the process ends.
    pub struct Claim {
        mutex: HANDLE,
    }

    impl Drop for Claim {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateMutexW and is closed only here.
            unsafe { CloseHandle(self.mutex) };
        }
    }

    pub fn claim(show: bool, requests: Sender<()>) -> io::Result<Option<Claim>> {
        let name = wide(MUTEX_NAME);
        // SAFETY: the name ends with 0; no security attributes means the defaults.
        let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        // SAFETY: read right after the call it reports on.
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if mutex.is_null() {
            return Err(io::Error::last_os_error());
        }
        if already {
            // SAFETY: the handle is valid and not used again.
            unsafe { CloseHandle(mutex) };
            if show {
                ask_to_show();
            }
            return Ok(None);
        }
        let name = wide(EVENT_NAME);
        // SAFETY: the name ends with 0. An auto-reset event, not set yet.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
        if event.is_null() {
            crate::log::line(&format!(
                "could not listen for launches: {}",
                io::Error::last_os_error()
            ));
        } else {
            // A HANDLE is a pointer, so it crosses to the thread as a number.
            let event = event as usize;
            thread::Builder::new()
                .name("instance".into())
                .spawn(move || serve(event as HANDLE, requests))?;
        }
        Ok(Some(Claim { mutex }))
    }

    /// Passes each signal on to the app, until the app stops listening.
    fn serve(event: HANDLE, requests: Sender<()>) {
        loop {
            // SAFETY: the event stays open for the life of the process.
            let woke = unsafe { WaitForSingleObject(event, INFINITE) };
            if woke != WAIT_OBJECT_0 || requests.send(()).is_err() {
                return;
            }
        }
    }

    /// Signals the running copy to show its window. It may be starting up still, so this
    /// tries for a short while.
    fn ask_to_show() {
        let name = wide(EVENT_NAME);
        for _ in 0..OPEN_TRIES {
            // SAFETY: the name ends with 0; the right asked for only lets it set the event.
            let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
            if !event.is_null() {
                // SAFETY: the handle is valid and closed right after.
                unsafe {
                    SetEvent(event);
                    CloseHandle(event);
                }
                return;
            }
            thread::sleep(OPEN_PAUSE);
        }
        crate::log::line("another copy is running but did not answer");
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use std::io;
    use std::sync::mpsc::Sender;

    pub struct Claim;

    pub fn claim(_show: bool, _requests: Sender<()>) -> io::Result<Option<Claim>> {
        Ok(Some(Claim))
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::imp::claim_in;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_second_launch_shows_the_first_and_does_not_run() {
        let dir =
            std::env::temp_dir().join(format!("desktop-fixes-instance-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (sender, requests) = mpsc::channel();
        let first = claim_in(&dir, true, sender).unwrap();
        assert!(first.is_some());

        // A launch with the computer stays quiet.
        let (quiet, _) = mpsc::channel();
        assert!(claim_in(&dir, false, quiet).unwrap().is_none());
        assert!(requests.recv_timeout(Duration::from_millis(300)).is_err());

        let (second, _) = mpsc::channel();
        assert!(claim_in(&dir, true, second).unwrap().is_none());
        assert!(requests.recv_timeout(Duration::from_secs(5)).is_ok());

        // Once the first copy is gone, the next launch runs.
        drop(first);
        let (third, _) = mpsc::channel();
        assert!(claim_in(&dir, true, third).unwrap().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
