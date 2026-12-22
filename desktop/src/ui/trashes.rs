//! Trash bins: every Trash on this computer with what it holds. Emptying deletes for good,
//! so it always asks first, in the warning color.

use allclean_engine::Category;
use allclean_engine::trashes::{TrashBin, TrashKind};
use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};

use crate::app::{Confirm, Phase, Root, trash_bins_title, trash_name_en, trash_name_es};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::ui::category::{BAR_ROOM, ROW_HEIGHT, SIZE_COLUMN, floating_bar};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

impl Root {
    pub(super) fn trashes_page(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let tint = theme.tint(Category::Browsers);
        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .child(
                kit::page_header(
                    Icon::Recycle,
                    tint,
                    trash_bins_title(),
                    tr(
                        "A Lixeira de cada disco e o que ainda ocupa espaço nela.",
                        &format!(
                            "The {} of each disk and the space it still takes.",
                            trash_name_en()
                        ),
                        &format!(
                            "La {} de cada disco y el espacio que todavía ocupa.",
                            trash_name_es().to_lowercase()
                        ),
                    ),
                    theme,
                )
                .child(
                    kit::controls_row().child(div().flex_1()).child(
                        kit::button_with_icon(
                            "trashes-refresh",
                            Icon::RotateCw,
                            tr("Atualizar", "Refresh", "Actualizar"),
                            Kind::Secondary,
                            !self.trashes.emptying,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.load_trashes(cx))),
                    ),
                ),
            );

        let has_any = self.trashes.bins.iter().any(|b| b.items > 0);
        let body = if self.trashes.phase == Phase::Loaded && has_any {
            let mut list = div()
                .id("trash-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(BAR_ROOM))
                .flex()
                .flex_col();
            for bin in &self.trashes.bins {
                list = list.child(self.trash_row(bin, theme, cx));
            }
            list.into_any_element()
        } else {
            self.trashes_state(theme, cx).into_any_element()
        };

        let (bins, _, size) = self.trashes.chosen_total();
        let bar = (self.trashes.phase == Phase::Loaded && has_any).then(|| {
            let enabled = bins > 0 && !self.trashes.emptying;
            let chosen = i18n::count(
                bins,
                ("selecionada", "selecionadas"),
                ("selected", "selected"),
                ("seleccionada", "seleccionadas"),
            );
            let summary = if bins == 0 {
                i18n::nothing_selected()
            } else {
                format!("{chosen} · {}", i18n::bytes(size))
            };
            floating_bar(
                summary,
                Some(tr(
                    "Esvaziar apaga para sempre. Não dá para desfazer.",
                    "Emptying deletes forever. This can't be undone.",
                    "Vaciar borra para siempre. No se puede deshacer.",
                )),
                self.trashes
                    .emptying
                    .then(|| tr("Esvaziando…", "Emptying…", "Vaciando…")),
                kit::button(
                    "empty-trashes",
                    tr("Esvaziar…", "Empty…", "Vaciar…"),
                    Kind::Danger,
                    enabled,
                    theme,
                )
                .when(enabled, |b| {
                    b.on_click(cx.listener(|this, _, window, cx| {
                        this.ask_confirm(Confirm::EmptyTrashes, window, cx)
                    }))
                })
                .into_any_element(),
                theme,
            )
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .child(header)
            .child(kit::divider(theme))
            .child(body)
            .children(bar)
    }

    fn trashes_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let message = kit::state_message(theme);
        match self.trashes.phase {
            Phase::Idle | Phase::Loading => message
                .child(kit::spinner("trashes-spinner", theme))
                .child(kit::state_title(
                    tr(
                        "Olhando as lixeiras…",
                        "Looking at the trash bins…",
                        "Revisando las papeleras…",
                    ),
                    theme,
                )),
            Phase::Failed => message
                .child(kit::state_icon(Icon::Alert, theme.warning))
                .child(kit::state_title(
                    tr(
                        "Não deu para ler as lixeiras.",
                        "The trash bins couldn't be read.",
                        "No se pudieron leer las papeleras.",
                    ),
                    theme,
                ))
                .child(kit::state_action(
                    kit::button(
                        "retry-trashes",
                        tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.load_trashes(cx))),
                )),
            Phase::Loaded => message
                .child(kit::state_brush(theme))
                .child(kit::state_title(
                    tr(
                        "As lixeiras estão vazias",
                        "The trash bins are empty",
                        "Las papeleras están vacías",
                    ),
                    theme,
                ))
                .child(kit::state_detail(tr(
                    "Nada esperando para ser apagado de vez.",
                    "Nothing waiting to be deleted for good.",
                    "Nada esperando a borrarse del todo.",
                ))),
        }
    }

    fn trash_row(&self, bin: &TrashBin, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let has_items = bin.items > 0;
        let checked = has_items && self.trashes.selected.contains(&bin.id);
        let id = bin.id.clone();
        let place = match (&bin.kind, &bin.volume) {
            (TrashKind::Home, _) => tr(
                "Na sua pasta pessoal",
                "In your home folder",
                "En tu carpeta personal",
            ),
            (_, Some(volume)) => volume.clone(),
            (_, None) => bin.path.clone(),
        };
        let items = if has_items {
            i18n::count(
                bin.items as usize,
                ("item", "itens"),
                ("item", "items"),
                ("elemento", "elementos"),
            )
        } else {
            tr("Vazia", "Empty", "Vacía")
        };
        let hover = theme.text.opacity(0.035);
        div()
            .id(SharedString::from(format!("trash:{}", bin.id)))
            .w_full()
            .h(px(ROW_HEIGHT + space::S))
            .flex_none()
            .hover(move |s| s.bg(hover))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .when(has_items, |row| {
                let id = bin.id.clone();
                row.cursor_pointer().on_click(
                    cx.listener(move |this, _, _, cx| this.set_trash_selected(&id, !checked, cx)),
                )
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("trash-check:{}", bin.id)),
                    checked,
                    has_items,
                    bin.name.clone(),
                    theme,
                )
                .when(has_items, |c| {
                    c.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_trash_selected(&id, !checked, cx)
                    }))
                }),
            )
            .child(kit::icon_tile(
                Icon::Recycle,
                theme.tint(Category::Browsers),
                32.0,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(bin.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(place),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(text_size::CAPTION))
                    .text_color(theme.text_secondary)
                    .child(items),
            )
            .child(
                div()
                    .w(px(SIZE_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if has_items {
                        theme.text
                    } else {
                        theme.text_secondary
                    })
                    .child(i18n::bytes(bin.size)),
            )
            .child(self.reveal_button(&bin.path, &bin.name, theme, cx))
    }
}
