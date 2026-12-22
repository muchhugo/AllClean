// No console window behind the app in Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! AllClean for Windows and Linux, built on GPUI. The cleaning itself is the
//! shared Rust engine (`allclean_engine`), the same one the Mac app uses.

mod app;
mod app_icons;
mod assets;
mod autostart;
mod i18n;
mod input;
mod instance;
mod log;
mod settings;
mod system;
mod theme;
mod tokens;
mod tools;
mod tray;
mod ui;
mod update;
mod watch;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Entity, Global, SharedString, Subscription,
    TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px, size,
};

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use app::Root;
use assets::Assets;
use theme::Theme;

/// The one app state, kept while the window is closed to the tray.
struct Main {
    root: Entity<Root>,
    window: Option<AnyWindowHandle>,
    _appearance: Option<Subscription>,
    /// Keeps other launches from starting a second copy.
    _instance: instance::Claim,
}

impl Global for Main {}

/// Started with the computer: wait in the tray instead of opening the window.
pub const BACKGROUND_FLAG: &str = "--background";

/// How often the app looks whether another launch asked for the window.
const LAUNCH_POLL: Duration = Duration::from_millis(250);

fn main() {
    // Started by the system as administrator for a clean: do only that, before anything
    // else of the app (no window, no log, no single-instance check).
    if let Some(code) = allclean_engine::elevated::helper_from_args(std::env::args_os()) {
        std::process::exit(code);
    }
    log::init();
    let background = std::env::args().skip(1).any(|arg| arg == BACKGROUND_FLAG);
    let (claim, launches) = match instance::claim(!background) {
        instance::Launch::First { claim, requests } => (claim, requests),
        instance::Launch::AlreadyRunning => return,
    };
    // HTTPS for the update check uses rustls with ring: it builds for every
    // target without extra tools. The check only reads a public version number.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            ui::bind_keys(cx);
            input::bind_keys(cx);
            // The scan animation and spinners stand still when the system asks for less motion.
            cx.set_reduce_motion(system::reduce_motion());
            let translucent = !matches!(
                system::window_background(),
                gpui::WindowBackgroundAppearance::Opaque
            );
            cx.set_global(Theme::new(
                false,
                translucent,
                SharedString::from(system::ui_font()),
                SharedString::from(system::mono_font()),
            ));
            let root = cx.new(Root::new);
            cx.set_global(Main {
                root,
                window: None,
                _appearance: None,
                _instance: claim,
            });
            show_on_later_launches(launches, cx);

            // With the tray icon on, closing the window keeps AllClean running there.
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    let root = cx.global::<Main>().root.clone();
                    let keep = root.read(cx).tray_running();
                    cx.global_mut::<Main>().window = None;
                    if !keep {
                        root.update(cx, |root, cx| root.request_quit(cx));
                    }
                }
            })
            .detach();

            // Without a tray icon there would be no way back to a hidden window.
            let in_tray = cx.global::<Main>().root.read(cx).tray_running();
            if !(background && in_tray) {
                show_window(cx);
                cx.activate(true);
            }
        });
}

/// A later launch asked for the window: bring it forward, from the tray if need be.
fn show_on_later_launches(launches: Receiver<()>, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LAUNCH_POLL).await;
            let mut asked = false;
            loop {
                match launches.try_recv() {
                    Ok(()) => asked = true,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if asked {
                cx.update(|cx| {
                    show_window(cx);
                    cx.activate(true);
                });
            }
        }
    })
    .detach();
}

/// Brings the window forward, or opens it again after it was closed to the tray.
pub fn show_window(cx: &mut App) {
    if let Some(handle) = cx.global::<Main>().window
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let root = cx.global::<Main>().root.clone();
    let bounds = Bounds::centered(None, size(px(1080.0), px(720.0)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("AllClean".into()),
            ..Default::default()
        }),
        window_background: system::window_background(),
        window_decorations: Some(WindowDecorations::Server),
        window_min_size: Some(size(px(820.0), px(560.0))),
        app_id: Some("allclean".into()),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        let appearance = root.read(cx).settings.appearance;
        Theme::refresh(appearance, window, cx);
        let watched = root.clone();
        let subscription = window.observe_window_appearance(move |window, cx| {
            let appearance = watched.read(cx).settings.appearance;
            Theme::refresh(appearance, window, cx);
            window.refresh();
        });
        // The first close with the tray icon on says once that AllClean stays there.
        let asked = root.clone();
        window.on_window_should_close(cx, move |window, cx| {
            asked.update(cx, |root, cx| root.window_may_close(window, cx))
        });
        let main = cx.global_mut::<Main>();
        main.window = Some(window.window_handle());
        main._appearance = Some(subscription);
        let focus = root.read(cx).first_focus();
        window.focus(&focus, cx);
        root.update(cx, |root, cx| root.play_entrance(cx));
        root
    })
    .detach();
}
