//! Checks made now and then while AllClean runs, in the window or only in the tray: a
//! notification when the disk is getting full (once per episode), and, when the person
//! turned it on, a weekly reminder to scan. Neither scans nor cleans anything.
//!
//! The rules live in the engine ([`allclean_engine::space_watch`]); this side reads the
//! disk, keeps the state in the settings and posts the notification.

use std::time::{Duration, SystemTime};

use allclean_engine::space_watch::{self, WatchRequest, WatchVerdict};
use gpui::Context;

use crate::app::Root;
use crate::i18n::{self, tr};
use crate::system;

/// How often the disk is looked at. Reading the free space costs next to nothing.
const WATCH_TICK: Duration = Duration::from_secs(15 * 60);

impl Root {
    /// Checks a minute after launch, then every [`WATCH_TICK`], for as long as the app runs.
    pub(crate) fn schedule_watch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut wait = Duration::from_secs(60);
            loop {
                cx.background_executor().timer(wait).await;
                wait = WATCH_TICK;
                if this.update(cx, |this, cx| this.watch_once(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn watch_once(&mut self, cx: &mut Context<Self>) {
        let settings = &self.settings;
        if !settings.low_space_alert && !settings.scan_reminder {
            return;
        }
        let (free, total) = system::disk_space(&allclean_engine::fsutil::home()).unwrap_or((0, 0));
        let verdict = space_watch::check(&WatchRequest {
            free,
            total,
            low_space_alerted: settings.low_space_alerted,
            now: unix_now(),
            last_scan: settings.last_scan.map(|s| s.scanned_at),
            last_reminder: settings.last_reminder,
        });
        self.act_on(&verdict, free, cx);
    }

    fn act_on(&mut self, verdict: &WatchVerdict, free: u64, cx: &mut Context<Self>) {
        let mut changed = false;
        if self.settings.low_space_alert {
            if verdict.notify_low_space {
                self.tell(low_space_title(), low_space_body(free), cx);
            }
            changed |= self.settings.low_space_alerted != verdict.low_space_alerted;
            self.settings.low_space_alerted = verdict.low_space_alerted;
        }
        if self.settings.scan_reminder && verdict.remind_to_scan {
            self.tell(reminder_title(), reminder_body(), cx);
            self.settings.last_reminder = Some(unix_now());
            changed = true;
        }
        if changed {
            self.settings.save();
        }
    }

    /// A system notification where the desktop has one; the toast too, for an open window.
    fn tell(&mut self, title: String, body: String, cx: &mut Context<Self>) {
        notify(&title, &body);
        self.show_toast(body, cx);
    }

    pub fn toggle_low_space_alert(&mut self, cx: &mut Context<Self>) {
        self.settings.low_space_alert = !self.settings.low_space_alert;
        // A new start: an episode going on is said again once turned back on.
        self.settings.low_space_alerted = false;
        self.settings.save();
        cx.notify();
    }

    pub fn toggle_scan_reminder(&mut self, cx: &mut Context<Self>) {
        self.settings.scan_reminder = !self.settings.scan_reminder;
        if self.settings.scan_reminder {
            // The week counts from now, not from a scan long ago.
            self.settings.last_reminder = Some(unix_now());
        }
        self.settings.save();
        cx.notify();
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn low_space_title() -> String {
    tr(
        "Pouco espaço no disco",
        "Low disk space",
        "Poco espacio en el disco",
    )
}

pub fn low_space_body(free: u64) -> String {
    let size = i18n::bytes(free);
    tr(
        &format!("Só {size} livres. Abra o AllClean para ver o que dá para liberar."),
        &format!("Only {size} free. Open AllClean to see what you can free."),
        &format!("Solo {size} libres. Abre AllClean para ver qué puedes liberar."),
    )
}

fn reminder_title() -> String {
    tr(
        "Hora de uma análise",
        "Time for a scan",
        "Hora de un análisis",
    )
}

fn reminder_body() -> String {
    tr(
        "Faz uma semana desde a última análise. O AllClean só mostra o que achar, nada sai sem você escolher.",
        "It's been a week since the last scan. AllClean only shows what it finds; nothing goes unless you choose it.",
        "Ha pasado una semana desde el último análisis. AllClean solo muestra lo que encuentra; nada se va sin que lo elijas.",
    )
}

/// Posts a desktop notification. On Linux it goes to the notification server over the
/// session bus, on its own thread so a slow bus never holds the app. Windows has no
/// notification here yet: the tray app shows the toast in its window instead.
fn notify(title: &str, body: &str) {
    #[cfg(target_os = "linux")]
    {
        let (title, body) = (title.to_string(), body.to_string());
        let _ = std::thread::Builder::new()
            .name("notify".into())
            .spawn(move || linux::notify(&title, &body));
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (title, body);
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;

    use gtk::gio;
    use gtk::glib::Variant;
    use gtk::glib::prelude::ToVariant;

    /// `org.freedesktop.Notifications.Notify`, which every Linux desktop answers.
    pub fn notify(title: &str, body: &str) {
        let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
            return;
        };
        let actions: Vec<String> = Vec::new();
        let hints: HashMap<String, Variant> = HashMap::new();
        let args = (
            "AllClean", 0u32, "allclean", title, body, actions, hints, -1i32,
        )
            .to_variant();
        let sent = bus.call_sync(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Notify",
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            5_000,
            gio::Cancellable::NONE,
        );
        if let Err(error) = sent {
            crate::log::line(&format!("notification: {error}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_low_space_message_names_what_is_free() {
        let body = low_space_body(3_000_000_000);
        assert!(body.contains(&i18n::bytes(3_000_000_000)), "{body}");
    }
}
