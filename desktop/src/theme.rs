//! Colors and sizes for every view, resolved for light or dark mode.
//! Views read these and never write a color or size of their own.

use allclean_engine::Category;
use gpui::{App, Global, Hsla, SharedString, Window, WindowAppearance, rgb};

use crate::settings::Appearance;
use crate::tokens::{self, Pair};

pub use crate::tokens::{radius, space, text_size};

/// The red of a destructive button in dark mode: white text on it stays readable.
const DARK_DANGER_BUTTON: u32 = 0xD92D20;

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
    /// Fill of a destructive button. Dark mode's light red is for text; white on it is
    /// hard to read, so the button takes a deeper red there.
    pub danger_button: Hsla,
    /// The two ends of the app icon's blue, for the disc behind the brush.
    pub icon_start: Hsla,
    pub icon_end: Hsla,
    /// The brush on that disc: the same light shades in both modes, like the app icon.
    pub brush_handle: Hsla,
    pub brush_bristles: Hsla,
}

impl Global for Theme {}

/// One color per kind of item, so the chart, the cards and the scan animation match.
/// The same system colors the Mac app uses, in their light and dark versions.
fn tint_pair(category: Category) -> Pair {
    match category {
        Category::System => tokens::BRAND,
        // Cyan, purple, orange, teal and pink.
        Category::Browsers => Pair {
            light: 0x32ADE6,
            dark: 0x64D2FF,
        },
        Category::Ai => Pair {
            light: 0xAF52DE,
            dark: 0xBF5AF2,
        },
        Category::Orphans => Pair {
            light: 0xFF9500,
            dark: 0xFF9F0A,
        },
        Category::Developer => Pair {
            light: 0x30B0C7,
            dark: 0x40C8E0,
        },
        Category::OldFiles => Pair {
            light: 0xFF2D55,
            dark: 0xFF375F,
        },
        // A quiet gray: this category is about what a browser remembers, not space.
        Category::Privacy => Pair {
            light: 0x8E8E93,
            dark: 0x98989D,
        },
    }
}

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
            danger_button: if dark {
                rgb(DARK_DANGER_BUTTON).into()
            } else {
                c(tokens::DANGER)
            },
            icon_start: rgb(tokens::ICON_GRADIENT_START).into(),
            icon_end: rgb(tokens::ICON_GRADIENT_END).into(),
            brush_handle: pick(tokens::BRAND_ICE, false),
            brush_bristles: pick(tokens::BRAND_LIGHT, false),
        }
    }

    /// The color of one kind of item.
    pub fn tint(&self, category: Category) -> Hsla {
        pick(tint_pair(category), self.dark)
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
