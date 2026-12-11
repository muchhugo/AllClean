//! The icon in the system tray (Windows notification area, Linux status area):
//! how much can be freed, Open and Quit. It lives on its own thread with its own
//! event loop (GTK on Linux, a Win32 message pump on Windows), so it never waits on the UI.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::i18n::tr;

const ICON: &[u8] = include_bytes!("../assets/brand/tray-32.rgba");

pub enum Event {
    Open,
    Quit,
}

enum Command {
    Total(String),
    Stop,
}

/// Handle to a running tray icon. Dropping it removes the icon.
pub struct Tray {
    commands: Sender<Command>,
}

impl Tray {
    /// Starts the icon. Events arrive on the returned receiver.
    pub fn start(total: String) -> Option<(Tray, Receiver<Event>)> {
        if !available() {
            crate::log::line("no tray support on this desktop");
            return None;
        }
        let (commands, inbox) = mpsc::channel();
        let (events_out, events) = mpsc::channel();
        thread::Builder::new()
            .name("tray".into())
            .spawn(move || run(total, inbox, events_out))
            .ok()?;
        Some((Tray { commands }, events))
    }

    pub fn set_total(&self, text: String) {
        let _ = self.commands.send(Command::Total(text));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
    }
}

pub fn total_label(text: &str) -> String {
    if text.is_empty() {
        tr("Ainda não analisado", "Not scanned yet")
    } else {
        tr(&format!("{text} para liberar"), &format!("{text} to free"))
    }
}

fn run(total: String, inbox: Receiver<Command>, events: Sender<Event>) {
    #[cfg(target_os = "linux")]
    if gtk::init().is_err() {
        crate::log::line("tray: GTK did not start");
        return;
    }

    let summary = MenuItem::new(total_label(&total), false, None);
    let open = MenuItem::new(tr("Abrir AllClean", "Open AllClean"), true, None);
    let quit = MenuItem::new(tr("Sair", "Quit"), true, None);
    let menu = Menu::new();
    if menu
        .append_items(&[&summary, &PredefinedMenuItem::separator(), &open, &quit])
        .is_err()
    {
        return;
    }
    let Ok(icon) = Icon::from_rgba(ICON.to_vec(), 32, 32) else {
        return;
    };
    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("AllClean")
        .with_icon(icon)
        .build()
    {
        Ok(tray) => tray,
        Err(error) => {
            crate::log::line(&format!("tray: {error}"));
            return;
        }
    };

    let (open_id, quit_id) = (open.id().clone(), quit.id().clone());
    loop {
        pump();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            let out = if event.id == open_id {
                Some(Event::Open)
            } else if event.id == quit_id {
                Some(Event::Quit)
            } else {
                None
            };
            if let Some(out) = out
                && events.send(out).is_err()
            {
                return;
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            // A left click on the icon opens the window, as on most Windows tray apps.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && events.send(Event::Open).is_err()
            {
                return;
            }
        }
        match inbox.recv_timeout(Duration::from_millis(50)) {
            Ok(Command::Total(text)) => {
                summary.set_text(total_label(&text));
                let tip = if text.is_empty() {
                    "AllClean".to_string()
                } else {
                    format!("AllClean · {}", total_label(&text))
                };
                let _ = tray.set_tooltip(Some(tip));
            }
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    drop(tray);
    pump();
}

/// Lets the tray's own event loop handle what is waiting.
fn pump() {
    #[cfg(target_os = "linux")]
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
        };
        // SAFETY: standard message loop for windows owned by this thread.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// On Linux the tray needs the AppIndicator library; without it the crate would panic.
fn available() -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::ffi::CStr;
        let names: [&CStr; 4] = [
            c"libayatana-appindicator3.so.1",
            c"libappindicator3.so.1",
            c"libayatana-appindicator3.so",
            c"libappindicator3.so",
        ];
        names.iter().any(|name| {
            // SAFETY: probing a shared library by name; the handle is closed at once.
            unsafe {
                let handle = libc::dlopen(name.as_ptr(), libc::RTLD_LAZY);
                if handle.is_null() {
                    false
                } else {
                    libc::dlclose(handle);
                    true
                }
            }
        })
    }
    #[cfg(not(target_os = "linux"))]
    true
}
