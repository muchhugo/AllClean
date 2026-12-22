//! The icon in the system tray (Windows notification area, Linux status area):
//! how much cleaning can take, Open and Quit. It lives on its own thread with its own
//! event loop (GTK on Linux, a Win32 message pump on Windows), so it never waits on the UI.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::{self, tr};
use crate::settings::ScanSummary;

const ICON: &[u8] = include_bytes!("../assets/brand/tray-32.rgba");

/// How long `start` waits for the tray thread to say whether the icon is up.
const READY_WAIT: Duration = Duration::from_secs(5);

pub enum Event {
    Open,
    Quit,
}

enum Command {
    Show {
        summary: Option<String>,
        events: Sender<Event>,
        ready: Sender<bool>,
    },
    Summary(Option<String>),
    Hide,
}

/// Handle to the tray icon while it is shown. Dropping it hides the icon.
pub struct Tray {
    commands: Sender<Command>,
}

impl Tray {
    /// Shows the icon. Events arrive on the returned receiver, which disconnects
    /// if the icon goes away. None when this desktop can't show one.
    pub fn start(summary: Option<String>) -> Option<(Tray, Receiver<Event>)> {
        if !available() {
            crate::log::line("no tray support on this desktop");
            return None;
        }
        let commands = worker()?;
        let (events_out, events) = mpsc::channel();
        let (ready_out, ready) = mpsc::channel();
        commands
            .send(Command::Show {
                summary,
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

    /// The line at the top of the menu, from [`summary`]; None before any scan.
    pub fn set_summary(&self, summary: Option<String>) {
        let _ = self.commands.send(Command::Summary(summary));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Hide);
    }
}

/// What the menu says cleaning can take: this session's scan, or the last one saved, with
/// its day, after a restart. Large files and duplicates are the person's own files, so they
/// stay out of it. None when no scan ever ran.
pub fn summary(current: Option<u64>, saved: Option<ScanSummary>) -> Option<String> {
    if let Some(total) = current {
        let size = i18n::bytes(total);
        return Some(tr(
            &format!("{size} para limpar"),
            &format!("{size} to clean up"),
            &format!("{size} para limpiar"),
        ));
    }
    let saved = saved?;
    let size = i18n::bytes(saved.total);
    let day = i18n::date(saved.scanned_at as f64);
    Some(tr(
        &format!("Última análise ({day}): {size} para limpar"),
        &format!("Last scan ({day}): {size} to clean up"),
        &format!("Último análisis ({day}): {size} para limpiar"),
    ))
}

fn summary_label(summary: Option<&str>) -> String {
    summary.map_or_else(
        || tr("Ainda não analisado", "Not scanned yet", "Aún no analizado"),
        str::to_string,
    )
}

fn tooltip(summary: Option<&str>) -> String {
    summary.map_or_else(|| "AllClean".to_string(), |s| format!("AllClean · {s}"))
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
                summary,
                events,
                ready,
            }) => {
                shown = None;
                if started {
                    shown = build(summary.as_deref(), events);
                }
                let _ = ready.send(shown.is_some());
            }
            Ok(Command::Summary(summary)) => {
                if let Some(s) = &shown {
                    s.summary.set_text(summary_label(summary.as_deref()));
                    let _ = s.tray.set_tooltip(Some(tooltip(summary.as_deref())));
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

fn build(text: Option<&str>, events: Sender<Event>) -> Option<Shown> {
    let summary = MenuItem::new(summary_label(text), false, None);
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
        .with_tooltip(tooltip(text))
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

/// Whether this desktop can show a tray icon. Asked once: the answer comes from the
/// session bus, which can take a moment.
pub fn available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(probe)
}

/// On Linux the tray needs the AppIndicator library; without it the crate would panic.
fn probe() -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn after_a_restart_the_tray_shows_the_last_scan() {
        assert_eq!(summary(None, None), None);
        let saved = ScanSummary {
            total: 3_000_000_000,
            scanned_at: 1_767_225_600,
        };
        let text = summary(None, Some(saved)).unwrap();
        assert!(text.contains("2026") && text.contains('3'), "{text}");
        // This session's scan wins over the saved one.
        let text = summary(Some(5_000_000_000), Some(saved)).unwrap();
        assert!(text.starts_with('5') && !text.contains("2026"), "{text}");
    }
}
