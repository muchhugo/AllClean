//! Colors and sizes for every view, resolved for light or dark mode.
//! Views read these and never write a color or size of their own.

use gpui::{App, Global, Hsla, SharedString, Window, WindowAppearance, rgb};

use crate::settings::Appearance;
use crate::tokens::{self, Pair};

pub use crate::tokens::{radius, space, text_size};

#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    /// The window shows the desktop through it (Mica or blur).
    pub translucent: bool,
    pub font: SharedString,
    pub mono: SharedString,
    pub brand: Hsla,
    pub brand_deep: Hsla,
    pub brand_light: Hsla,
    pub brand_ice: Hsla,
    /// Fill of the main button: white text on it stays readable in both modes.
    pub button: Hsla,
    pub window: Hsla,
    pub sidebar: Hsla,
    pub panel: Hsla,
    pub fill: Hsla,
    pub separator: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_tertiary: Hsla,
    pub on_brand: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

impl Global for Theme {}

fn pick(pair: Pair, dark: bool) -> Hsla {
    rgb(if dark { pair.dark } else { pair.light }).into()
}

impl Theme {
    pub fn new(dark: bool, translucent: bool, font: SharedString, mono: SharedString) -> Theme {
        let c = |pair| pick(pair, dark);
        let sidebar = c(tokens::SIDEBAR);
        Theme {
            dark,
            translucent,
            font,
            mono,
            brand: c(tokens::BRAND),
            brand_deep: c(tokens::BRAND_DEEP),
            brand_light: c(tokens::BRAND_LIGHT),
            brand_ice: c(tokens::BRAND_ICE),
            button: if dark {
                c(tokens::BRAND_DEEP)
            } else {
                c(tokens::BRAND)
            },
            window: c(tokens::WINDOW),
            sidebar: if translucent {
                sidebar.opacity(0.55)
            } else {
                sidebar
            },
            panel: c(tokens::PANEL),
            fill: c(tokens::FILL),
            separator: c(tokens::SEPARATOR),
            text: c(tokens::TEXT),
            text_secondary: c(tokens::TEXT_SECONDARY),
            text_tertiary: c(tokens::TEXT_TERTIARY),
            on_brand: c(tokens::ON_BRAND),
            warning: c(tokens::WARNING),
            danger: c(tokens::DANGER),
        }
    }

    pub fn get(cx: &App) -> &Theme {
        cx.global::<Theme>()
    }

    /// Recomputes the colors after a theme or system appearance change.
    pub fn refresh(appearance: Appearance, window: &Window, cx: &mut App) {
        let dark = match appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::System => matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        };
        let current = cx.try_global::<Theme>();
        let (translucent, font, mono) = current
            .map(|t| (t.translucent, t.font.clone(), t.mono.clone()))
            .unwrap_or_default();
        cx.set_global(Theme::new(dark, translucent, font, mono));
    }
}
