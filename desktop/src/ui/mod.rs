//! The window: sidebar on the left, the open page on the right, and the
//! toast, confirmation and update banner drawn over them.

mod branches;
mod category;
pub mod chart;
mod disk_map;
mod disk_picker;
mod duplicates;
pub mod entrance;
pub mod icons;
pub mod kit;
mod large_files;
mod orb;
mod overlays;
mod overview;
mod protection;
mod settings_page;
mod startup;
pub mod tour;
mod trashes;
mod treemap;
mod uninstaller;

use gpui::{
    App, Context, Decorations, FontWeight, IntoElement, KeyBinding, Render, Role, SharedString,
    Window, actions, div, prelude::*, px,
};

use crate::app::{
    Page, Phase, Root, SettingsTab, category_icon, category_title, group_icon, group_page,
    shown_categories, startup_title, trash_bins_title, uninstaller_title,
};
use crate::i18n::{self, tr};
use crate::settings::ScanGroup;
use crate::theme::{Theme, space, text_size};
use crate::tools::deep_scan::GroupState;
use entrance::Pose;
use icons::Icon;
use kit::icon;

actions!(allclean, [Tab, TabPrev, Scan, Escape, OpenSettings, Quit]);

pub const SIDEBAR_WIDTH: f32 = 240.0;
/// The app icon at the top of the sidebar.
const BRAND_TILE: f32 = 26.0;
/// Rows stay short so every tool fits in a small window, or close to it.
const NAV_ROW_HEIGHT: f32 = space::XL + space::XS;
/// The bar that shows the sidebar scrolls: its width, its distance from the edge and
/// its shortest length.
const THUMB_WIDTH: f32 = 3.0;
const THUMB_INSET: f32 = 3.0;
const THUMB_MIN: f32 = 24.0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", Tab, None),
        KeyBinding::new("shift-tab", TabPrev, None),
        KeyBinding::new("ctrl-r", Scan, None),
        KeyBinding::new("f5", Scan, None),
        KeyBinding::new("escape", Escape, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("ctrl-q", Quit, None),
    ]);
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::get(cx).clone();
        let client_frame = matches!(window.window_decorations(), Decorations::Client { .. });
        let pose = self.entrance_pose(window);
        let page: gpui::AnyElement = match self.page {
            Page::Overview => self.overview(&theme, cx).into_any_element(),
            Page::Category(category) => self.category_page(category, &theme, cx).into_any_element(),
            Page::LargeFiles => self.large_files_page(&theme, cx).into_any_element(),
            Page::DiskMap => self.disk_map_page(&theme, cx).into_any_element(),
            Page::Duplicates => self.duplicates_page(&theme, cx).into_any_element(),
            Page::Trashes => self.trashes_page(&theme, cx).into_any_element(),
            Page::Startup => self.startup_page(&theme, cx).into_any_element(),
            Page::Uninstaller => self.uninstaller_page(&theme, cx).into_any_element(),
            Page::Branches => self.branches_page(&theme, cx).into_any_element(),
            Page::Settings => self.settings_page(&theme, window, cx).into_any_element(),
        };

        div()
            .id("root")
            .role(Role::Application)
            .aria_label("AllClean")
            .key_context("AllClean")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Tab, window, cx| this.move_focus(true, window, cx)))
            .on_action(
                cx.listener(|this, _: &TabPrev, window, cx| this.move_focus(false, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Scan, _, cx| this.scan(cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                this.open_settings(SettingsTab::General, cx)
            }))
            .on_action(cx.listener(|this, _: &Quit, _, cx| this.request_quit(cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.showing_failures {
                    this.close_failures(window, cx);
                } else if this.confirm.is_some() {
                    this.dismiss_confirm(window, cx);
                } else if this.tour.is_some() {
                    this.finish_tour(window, cx);
                } else if this.page == Page::DiskMap && this.disk_map.phase == Phase::Loading {
                    // The map on screen comes first; a scan running behind it waits.
                    this.cancel_map(cx);
                } else if this.scan_busy() {
                    this.cancel_scan(cx);
                } else if this.page == Page::Duplicates {
                    this.cancel_dupes(cx);
                }
            }))
            .size_full()
            .flex()
            .font_family(theme.font.clone())
            .text_size(px(text_size::BODY))
            .text_color(theme.text)
            .when(!theme.translucent, |d| d.bg(theme.window))
            .child(
                div()
                    .relative()
                    .left(px(pose.sidebar_shift))
                    .opacity(pose.sidebar_opacity)
                    .h_full()
                    .flex()
                    .child(self.sidebar(&theme, pose, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .bg(theme.window)
                    .when(client_frame, |d| {
                        d.child(overlays::title_bar(&theme, window))
                    })
                    .children(self.update_banner(&theme, cx))
                    .child(
                        div()
                            .relative()
                            .top(px(pose.page_shift))
                            .opacity(pose.page_opacity)
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(page),
                    ),
            )
            .children(self.toast_view(&theme, cx))
            .children(self.tour_view(&theme, pose, cx))
            .children(self.confirm_view(&theme, cx))
            .children(self.failures_view(&theme, cx))
            .when(client_frame, |d| d.children(overlays::resize_edges()))
    }
}

impl Root {
    /// Where the entrance is this frame. While it plays, the next frame is asked for.
    fn entrance_pose(&mut self, window: &mut Window) -> Pose {
        match self.entrance.and_then(|entrance| entrance.pose()) {
            Some(pose) => {
                window.request_animation_frame();
                pose
            }
            None => {
                self.entrance = None;
                Pose::AT_REST
            }
        }
    }

    fn sidebar(&self, theme: &Theme, pose: Pose, cx: &mut Context<Self>) -> impl IntoElement {
        let section = |label: String| {
            div()
                .flex_none()
                .px(px(space::M))
                .pt(px(space::M))
                .pb(px(space::XS))
                .text_size(px(text_size::CAPTION))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_tertiary)
                .child(label)
        };
        let mut nav = div()
            .id("sidebar-list")
            .role(Role::Navigation)
            .aria_label(tr("Seções", "Sections", "Secciones"))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.sidebar_scroll)
            .px(px(space::S))
            .pb(px(space::S))
            .flex()
            .flex_col()
            .gap(px(1.0))
            .child(self.nav_row(
                "nav-overview",
                Page::Overview,
                Icon::Gauge,
                tr("Visão geral", "Overview", "Visión general"),
                self.freeable().total(),
                theme,
                cx,
            ))
            .child(section(tr("Limpeza", "Cleanup", "Limpieza")));
        for category in shown_categories(self.settings.show_privacy) {
            nav = nav.child(self.nav_row(
                SharedString::from(format!("nav-{category:?}")),
                Page::Category(category),
                category_icon(category),
                category_title(category),
                self.total_in(category),
                theme,
                cx,
            ));
        }
        for group in ScanGroup::SHOWN {
            nav = nav.child(self.group_row(group, theme, cx));
        }
        nav = nav
            .child(section(tr("Ferramentas", "Tools", "Herramientas")))
            .child(self.nav_row(
                "nav-disk-map",
                Page::DiskMap,
                Icon::LayoutDashboard,
                tr("Mapa do disco", "Disk map", "Mapa del disco"),
                0,
                theme,
                cx,
            ))
            .child(self.nav_row(
                "nav-trashes",
                Page::Trashes,
                Icon::Recycle,
                trash_bins_title(),
                self.trashes.total(),
                theme,
                cx,
            ))
            .child(self.nav_row(
                "nav-startup",
                Page::Startup,
                Icon::Power,
                startup_title(),
                0,
                theme,
                cx,
            ))
            .child(self.nav_row(
                "nav-uninstaller",
                Page::Uninstaller,
                Icon::Package,
                uninstaller_title(),
                0,
                theme,
                cx,
            ));

        div()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.separator)
            .child(
                div()
                    .id("brand")
                    .role(Role::Heading)
                    .aria_label("AllClean")
                    .flex()
                    .items_center()
                    .gap(px(space::S))
                    .px(px(space::L))
                    .pt(px(space::L))
                    .pb(px(space::S))
                    .child(
                        div()
                            .size(px(BRAND_TILE))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .child(kit::brand_tile(BRAND_TILE * pose.grow)),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::SECTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("AllClean"),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(nav)
                    .child(self.sidebar_scroll_thumb(theme)),
            )
            // Settings and the disk stay at the foot, under a line, wherever the list scrolls,
            // so a row scrolled behind them never reads as part of them.
            .child(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(theme.separator)
                    .px(px(space::S))
                    .pt(px(space::S))
                    .pb(px(space::XS))
                    .child(self.nav_row(
                        "nav-settings",
                        Page::Settings,
                        Icon::Settings,
                        tr("Ajustes", "Settings", "Ajustes"),
                        0,
                        theme,
                        cx,
                    )),
            )
            .child(self.disk_usage(theme))
    }

    #[allow(clippy::too_many_arguments)]
    fn nav_row(
        &self,
        id: impl Into<gpui::ElementId>,
        page: Page,
        glyph: Icon,
        title: String,
        size: u64,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let trailing = (size > 0).then(|| nav_value(i18n::bytes(size), theme).into_any_element());
        self.nav_entry(id, page, glyph, title, trailing, theme, cx)
    }

    /// A scan group in the Cleanup list: what its page holds, or a spinner while it searches.
    fn group_row(
        &self,
        group: ScanGroup,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let trailing = match self.group_state(group) {
            GroupState::Running => Some(
                kit::spinner(SharedString::from(format!("nav-spin-{group:?}")), theme)
                    .into_any_element(),
            ),
            // Branches take no space of their own, so they show how many there are.
            GroupState::Found { size: 0, count } => {
                Some(nav_value(count.to_string(), theme).into_any_element())
            }
            GroupState::Found { size, .. } => {
                Some(nav_value(i18n::bytes(size), theme).into_any_element())
            }
            _ => None,
        };
        self.nav_entry(
            SharedString::from(format!("nav-{group:?}")),
            group_page(group),
            group_icon(group),
            group.title(),
            trailing,
            theme,
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn nav_entry(
        &self,
        id: impl Into<gpui::ElementId>,
        page: Page,
        glyph: Icon,
        title: String,
        trailing: Option<gpui::AnyElement>,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.page == page;
        let hover = theme.text.opacity(0.06);
        let title = SharedString::from(title);
        div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(selected)
            .h(px(NAV_ROW_HEIGHT))
            .flex_none()
            .px(px(space::S))
            .flex()
            .items_center()
            .gap(px(space::S))
            .rounded(px(crate::theme::radius::CONTROL))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|s| s.border_color(theme.brand))
            .cursor_pointer()
            .when(selected, |d| d.bg(theme.brand.opacity(0.14)))
            .when(!selected, |d| d.hover(move |s| s.bg(hover)))
            .on_click(cx.listener(move |this, _, _, cx| this.open(page, cx)))
            .child(icon(
                glyph,
                16.0,
                if selected {
                    theme.brand
                } else {
                    theme.text_secondary
                },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(selected, |d| {
                        d.font_weight(FontWeight::MEDIUM)
                            .text_color(theme.brand_deep)
                    })
                    .when(selected && theme.dark, |d| d.text_color(theme.text))
                    .child(title),
            )
            .children(trailing)
    }

    /// A thin bar at the sidebar's right edge whenever its list is taller than the room,
    /// so rows hidden below (the tools, in a small window) read as there.
    fn sidebar_scroll_thumb(&self, theme: &Theme) -> impl IntoElement {
        let handle = self.sidebar_scroll.clone();
        let color = theme.text.opacity(0.28);
        // Painted after the list is laid out, so the bar matches this frame's scroll.
        gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let viewport = f32::from(bounds.size.height);
                let max = f32::from(handle.max_offset().y);
                let Some((top, length)) =
                    scroll_thumb(viewport, max, -f32::from(handle.offset().y))
                else {
                    return;
                };
                let origin = gpui::point(
                    bounds.right() - px(THUMB_WIDTH + THUMB_INSET),
                    bounds.top() + px(top),
                );
                let thumb = gpui::Bounds::new(origin, gpui::size(px(THUMB_WIDTH), px(length)));
                window.paint_quad(gpui::fill(thumb, color).corner_radii(px(THUMB_WIDTH / 2.0)));
            },
        )
        .absolute()
        .inset_0()
    }

    /// Free space on the home disk, in a quiet box at the foot of the sidebar like the Mac's.
    fn disk_usage(&self, theme: &Theme) -> impl IntoElement {
        div()
            .flex_none()
            .mx(px(space::S))
            .mb(px(space::S))
            .when_some(self.disk, |d, (free, total)| {
                let used = total.saturating_sub(free);
                let fraction = used as f32 / total.max(1) as f32;
                let tint = if fraction > 0.9 {
                    theme.warning
                } else {
                    theme.brand
                };
                d.p(px(space::M))
                    .rounded(px(crate::theme::radius::PANEL))
                    .bg(theme.text.opacity(0.05))
                    .flex()
                    .flex_col()
                    .gap(px(space::XS + 2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::XS + 2.0))
                            .text_size(px(text_size::CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .child(icon(Icon::HardDrive, 13.0, theme.text_secondary))
                            .child(tr("Disco", "Disk", "Disco")),
                    )
                    .child(div().text_size(px(text_size::CALLOUT)).child(tr(
                        &format!("{} livres de {}", i18n::bytes(free), i18n::bytes(total)),
                        &format!("{} free of {}", i18n::bytes(free), i18n::bytes(total)),
                        &format!("{} libres de {}", i18n::bytes(free), i18n::bytes(total)),
                    )))
                    .child(
                        div()
                            .id("disk-bar")
                            .role(Role::ProgressIndicator)
                            .aria_label(tr("Espaço usado", "Space used", "Espacio usado"))
                            .aria_numeric_value((fraction * 100.0).round() as f64)
                            .w_full()
                            .h(px(space::XS + 1.0))
                            .rounded_full()
                            .bg(theme.text.opacity(0.08))
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .bg(tint)
                                    .w(gpui::relative(fraction)),
                            ),
                    )
            })
    }
}

/// Where the scroll bar sits along a list `viewport` tall that can scroll `max` and is
/// scrolled `scrolled` down: its top and length. None when everything fits.
fn scroll_thumb(viewport: f32, max: f32, scrolled: f32) -> Option<(f32, f32)> {
    if max < 1.0 || viewport <= THUMB_MIN {
        return None;
    }
    let length = (viewport * viewport / (viewport + max)).max(THUMB_MIN);
    let travel = (scrolled / max).clamp(0.0, 1.0);
    Some((travel * (viewport - length), length))
}

/// The quiet number at the end of a sidebar row.
fn nav_value(text: String, theme: &Theme) -> gpui::Div {
    div()
        .flex_none()
        .text_size(px(text_size::CAPTION))
        .text_color(theme.text_secondary)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scroll_bar_shows_only_when_rows_are_hidden() {
        assert_eq!(scroll_thumb(400.0, 0.0, 0.0), None);
        let (top, length) = scroll_thumb(400.0, 400.0, 0.0).unwrap();
        assert_eq!((top, length), (0.0, 200.0));
        let (top, length) = scroll_thumb(400.0, 400.0, 400.0).unwrap();
        assert_eq!(top + length, 400.0);
        // A very long list still gets a bar long enough to see.
        let (_, length) = scroll_thumb(400.0, 100_000.0, 0.0).unwrap();
        assert_eq!(length, THUMB_MIN);
    }
}
