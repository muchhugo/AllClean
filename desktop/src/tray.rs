//! The icon in the system tray (Windows notification area, Linux status area):
//! how much can be freed, Open and Quit. It lives on its own thread with its own
//! event loop (GTK on Linux, a Win32 message pump on Windows), so it never waits on the UI.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::tr;

const ICON: &[u8] = include_bytes!("../assets/brand/tray-32.rgba");

/// How long `start` waits for the tray thread to say whether the icon is up.
const READY_WAIT: Duration = Duration::from_secs(5);

pub enum Event {
    Open,
    Quit,
}

enum Command {
    Show {
        total: String,
        events: Sender<Event>,
        ready: Sender<bool>,
    },
    Total(String),
    Hide,
}

/// Handle to the tray icon while it is shown. Dropping it hides the icon.
pub struct Tray {
    commands: Sender<Command>,
}

impl Tray {
    /// Shows the icon. Events arrive on the returned receiver, which disconnects
    /// if the icon goes away. None when this desktop can't show one.
    pub fn start(total: String) -> Option<(Tray, Receiver<Event>)> {
        if !available() {
            crate::log::line("no tray support on this desktop");
            return None;
        }
        let commands = worker()?;
        let (events_out, events) = mpsc::channel();
        let (ready_out, ready) = mpsc::channel();
        commands
            .send(Command::Show {
                total,
                events: events_out,
                ready: ready_out,
            })
            .ok()?;
        if ready.recv_timeout(READY_WAIT) != Ok(true) {
            let _ = commands.send(Command::Hide);
            return None;
        }
        Some((Tray { commands }, events))
    }

    pub fn set_total(&self, text: String) {
        let _ = self.commands.send(Command::Total(text));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Hide);
    }
}

pub fn total_label(text: &str) -> String {
    if text.is_empty() {
        tr("Ainda não analisado", "Not scanned yet", "Aún no analizado")
    } else {
        tr(
            &format!("{text} para liberar"),
            &format!("{text} to free"),
            &format!("{text} para liberar"),
        )
    }
}

/// The one tray thread for the whole process. GTK may only be started on one
/// thread, so turning the icon off and on again reuses it.
fn worker() -> Option<Sender<Command>> {
    static WORKER: OnceLock<Mutex<Option<Sender<Command>>>> = OnceLock::new();
    let slot = WORKER.get_or_init(|| Mutex::new(None));
    let mut slot = slot.lock().ok()?;
    if slot.is_none() {
        let (commands, inbox) = mpsc::channel();
        thread::Builder::new()
            .name("tray".into())
            .spawn(move || run(inbox))
            .ok()?;
        *slot = Some(commands);
    }
    slot.clone()
}

/// What the icon needs while it is shown.
struct Shown {
    tray: TrayIcon,
    summary: MenuItem,
    open_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
    events: Sender<Event>,
}

fn run(inbox: Receiver<Command>) {
    #[cfg(target_os = "linux")]
    let started = gtk::init().is_ok();
    #[cfg(not(target_os = "linux"))]
    let started = true;
    if !started {
        crate::log::line("tray: GTK did not start");
    }

    let mut shown: Option<Shown> = None;
    loop {
        pump();
        if let Some(s) = &shown
            && !forward_events(s)
        {
            shown = None;
            pump();
        }
        match inbox.recv_timeout(Duration::from_millis(50)) {
            Ok(Command::Show {
                total,
                events,
                ready,
            }) => {
                shown = None;
                if started {
                    shown = build(&total, events);
                }
                let _ = ready.send(shown.is_some());
            }
            Ok(Command::Total(text)) => {
                if let Some(s) = &shown {
                    s.summary.set_text(total_label(&text));
                    let tip = if text.is_empty() {
                        "AllClean".to_string()
                    } else {
                        format!("AllClean · {}", total_label(&text))
                    };
                    let _ = s.tray.set_tooltip(Some(tip));
                }
            }
            Ok(Command::Hide) => {
                shown = None;
                pump();
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn build(total: &str, events: Sender<Event>) -> Option<Shown> {
    let summary = MenuItem::new(total_label(total), false, None);
    let open = MenuItem::new(
        tr("Abrir AllClean", "Open AllClean", "Abrir AllClean"),
        true,
        None,
    );
    let quit = MenuItem::new(tr("Sair", "Quit", "Salir"), true, None);
    let menu = Menu::new();
    menu.append_items(&[&summary, &PredefinedMenuItem::separator(), &open, &quit])
        .ok()?;
    let icon = Icon::from_rgba(ICON.to_vec(), 32, 32).ok()?;
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("AllClean")
        .with_icon(icon)
        .build()
        .map_err(|error| crate::log::line(&format!("tray: {error}")))
        .ok()?;
    Some(Shown {
        tray,
        summary,
        open_id: open.id().clone(),
        quit_id: quit.id().clone(),
        events,
    })
}

/// Passes clicks on to the app. False when the app stopped listening.
fn forward_events(s: &Shown) -> bool {
    while let Ok(event) = MenuEvent::receiver().try_recv() {
        let out = if event.id == s.open_id {
            Some(Event::Open)
        } else if event.id == s.quit_id {
            Some(Event::Quit)
        } else {
            None
        };
        if let Some(out) = out
            && s.events.send(out).is_err()
        {
            return false;
        }
    }
    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
        // A left click on the icon opens the window, as on most Windows tray apps.
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
            && s.events.send(Event::Open).is_err()
        {
            return false;
        }
    }
    true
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
        let library = names.iter().any(|name| {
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
        });
        library && has_status_host()
    }
    #[cfg(not(target_os = "linux"))]
    true
}

/// GNOME without the AppIndicator extension has no place to show the icon.
/// Without this check the icon would be invisible, and closing the window
/// would leave AllClean running with no way back to it.
#[cfg(target_os = "linux")]
fn has_status_host() -> bool {
    use gtk::gio;
    use gtk::glib::VariantTy;
    use gtk::glib::prelude::ToVariant;
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.kde.StatusNotifierWatcher",).to_variant()),
        Some(VariantTy::new("(b)").expect("valid type")),
        gio::DBusCallFlags::NONE,
        1_000,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.get::<(bool,)>())
    .is_some_and(|(owned,)| owned)
}
