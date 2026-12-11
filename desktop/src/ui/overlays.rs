//! What is drawn over the pages: update banner, toast, the Trash confirmation,
//! and a title bar for desktops that leave window frames to the app (GNOME on Wayland).

use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, IntoElement, MouseButton, ResizeEdge, Role,
    SharedString, Window, deferred, div, prelude::*, px,
};

use crate::app::{Confirm, Root, file_manager, trash_name};
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

const TITLE_BAR_HEIGHT: f32 = 36.0;
const EDGE: f32 = 6.0;

impl Root {
    pub(super) fn update_banner(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let release = self.available_release()?;
        if self.update_dismissed {
            return None;
        }
        Some(
            div()
                .id("update-banner")
                .role(Role::Banner)
                .px(px(space::XL))
                .py(px(space::S))
                .flex()
                .items_center()
                .gap(px(space::M))
                .bg(theme.brand_ice)
                .border_b_1()
                .border_color(theme.brand_light.opacity(0.6))
                .child(kit::icon(Icon::ArrowDownCircle, 16.0, theme.brand))
                .child(div().flex_1().child(tr(
                    &format!("O AllClean {} já saiu.", release.version),
                    &format!("AllClean {} is out.", release.version),
                    &format!("AllClean {} ya está disponible.", release.version),
                )))
                .child(
                    kit::button(
                        "banner-download",
                        tr(
                            "Baixar no GitHub",
                            "Download on GitHub",
                            "Descargar en GitHub",
                        ),
                        Kind::Primary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open_release(cx))),
                )
                .child(
                    kit::icon_button(
                        "banner-close",
                        Icon::X,
                        tr("Fechar aviso", "Close notice", "Cerrar aviso"),
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_dismissed = true;
                        cx.notify();
                    })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn toast_view(&self, theme: &Theme) -> Option<AnyElement> {
        let message = self.toast.clone()?;
        Some(
            deferred(
                div()
                    .absolute()
                    .bottom(px(96.0))
                    .left(px(crate::ui::SIDEBAR_WIDTH))
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        kit::floating(theme)
                            .id("toast")
                            .role(Role::Status)
                            .aria_label(SharedString::from(message.clone()))
                            .max_w(px(520.0))
                            .px(px(space::L))
                            .py(px(space::M))
                            .text_size(px(text_size::CALLOUT))
                            .child(message),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    pub(super) fn confirm_view(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let confirm = self.confirm?;
        let (count, size) = match confirm {
            Confirm::Items => match self.page {
                crate::app::Page::Category(c) => self.chosen_in(c),
                _ => (0, 0),
            },
            Confirm::LargeFiles => self.chosen_large(),
        };
        let size = i18n::bytes(size);
        let what = match confirm {
            Confirm::Items => i18n::count(
                count,
                ("item", "itens"),
                ("item", "items"),
                ("elemento", "elementos"),
            ),
            Confirm::LargeFiles => i18n::count(
                count,
                ("arquivo", "arquivos"),
                ("file", "files"),
                ("archivo", "archivos"),
            ),
        };
        let title = tr(
            &format!("Mover {what} à Lixeira?"),
            &format!("Move {what} to the {}?", trash_name()),
            &format!("¿Mover {what} a la {}?", trash_name()),
        );
        let message = match confirm {
            Confirm::Items => tr(
                &format!(
                    "Os itens selecionados serão movidos à Lixeira. Você pode restaurá-los pelo {}. O espaço em disco será liberado quando a Lixeira for esvaziada.",
                    file_manager()
                ),
                &format!(
                    "The selected items will be moved to the {0}. You can restore them from the {1}. The disk space is freed when the {0} is emptied.",
                    trash_name(),
                    file_manager()
                ),
                &format!(
                    "Los elementos seleccionados se moverán a la {0}. Puedes restaurarlos desde el {1}. El espacio en disco se libera cuando se vacía la {0}.",
                    trash_name(),
                    file_manager()
                ),
            ),
            Confirm::LargeFiles => tr(
                &format!(
                    "Os arquivos selecionados serão movidos à Lixeira. Você pode restaurá-los pelo {}.",
                    file_manager()
                ),
                &format!(
                    "The selected files will be moved to the {}. You can restore them from the {}.",
                    trash_name(),
                    file_manager()
                ),
                &format!(
                    "Los archivos seleccionados se moverán a la {}. Puedes restaurarlos desde el {}.",
                    trash_name(),
                    file_manager()
                ),
            ),
        };
        let scrim = theme.window.opacity(0.7);
        Some(
            deferred(
                div()
                    .id("confirm-scrim")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(scrim)
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_confirm(window, cx)))
                    .child(
                        kit::floating(theme)
                            .id("confirm-dialog")
                            .role(Role::AlertDialog)
                            .aria_label(SharedString::from(title.clone()))
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .w(px(440.0))
                            .p(px(space::XL))
                            .flex()
                            .flex_col()
                            .gap(px(space::M))
                            .child(
                                div()
                                    .text_size(px(text_size::SECTION))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(text_size::CALLOUT))
                                    .text_color(theme.text_secondary)
                                    .child(message),
                            )
                            .child(
                                div()
                                    .pt(px(space::S))
                                    .flex()
                                    .justify_end()
                                    .gap(px(space::S))
                                    .child(
                                        kit::button(
                                            "confirm-cancel",
                                            tr("Cancelar", "Cancel", "Cancelar"),
                                            Kind::Secondary,
                                            true,
                                            theme,
                                        )
                                        .track_focus(&self.dialog_focus)
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.dismiss_confirm(window, cx)
                                            }),
                                        ),
                                    )
                                    .child(
                                        kit::button(
                                            "confirm-trash",
                                            tr(
                                                &format!("Mover {size} à Lixeira"),
                                                &format!("Move {size} to the {}", trash_name()),
                                                &format!("Mover {size} a la {}", trash_name()),
                                            ),
                                            Kind::Danger,
                                            true,
                                            theme,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.confirm_trash(window, cx)
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

/// Drag area and window buttons, only where the desktop draws no frame.
pub(super) fn title_bar(theme: &Theme, window: &Window) -> impl IntoElement {
    let maximized = window.is_maximized();
    let control = |id: &'static str, glyph: Icon, label: String| {
        let hover = theme.fill;
        div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(label)
            .size(px(TITLE_BAR_HEIGHT - space::S))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::CONTROL))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|s| s.border_color(theme.brand))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(kit::icon(glyph, 14.0, theme.text_secondary))
    };
    div()
        .id("title-bar")
        .h(px(TITLE_BAR_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(space::XS))
        .px(px(space::S))
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count >= 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .child(
            control(
                "win-min",
                Icon::Minus,
                tr("Minimizar", "Minimize", "Minimizar"),
            )
            .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            control(
                "win-max",
                Icon::Square,
                if maximized {
                    tr("Restaurar", "Restore", "Restaurar")
                } else {
                    tr("Maximizar", "Maximize", "Maximizar")
                },
            )
            .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            control("win-close", Icon::X, tr("Fechar", "Close", "Cerrar"))
                .on_click(|_, window, _| window.remove_window()),
        )
}

/// Invisible strips on the window edges for resizing when the app draws the frame.
pub(super) fn resize_edges() -> Vec<AnyElement> {
    let edges = [
        (ResizeEdge::Top, CursorStyle::ResizeUpDown),
        (ResizeEdge::Bottom, CursorStyle::ResizeUpDown),
        (ResizeEdge::Left, CursorStyle::ResizeLeftRight),
        (ResizeEdge::Right, CursorStyle::ResizeLeftRight),
        (ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight),
    ];
    edges
        .into_iter()
        .map(|(edge, cursor)| {
            let strip = div().absolute().cursor(cursor).on_mouse_down(
                MouseButton::Left,
                move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(edge);
                },
            );
            let strip = match edge {
                ResizeEdge::Top => strip.top_0().left_0().right_0().h(px(EDGE)),
                ResizeEdge::Bottom => strip.bottom_0().left_0().right_0().h(px(EDGE)),
                ResizeEdge::Left => strip.top_0().bottom_0().left_0().w(px(EDGE)),
                ResizeEdge::Right => strip.top_0().bottom_0().right_0().w(px(EDGE)),
                _ => strip.bottom_0().right_0().size(px(EDGE * 2.0)),
            };
            strip.into_any_element()
        })
        .collect()
}
