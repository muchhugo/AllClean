//! Large files in the home folder. Anything on the never-delete list shows a lock.

use std::ops::Range;

use allclean_engine::LargeFile;
use gpui::{
    Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px, uniform_list,
};

use crate::app::{Confirm, LARGE_SIZES, Phase, Root};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::ui::category::{BAR_ROOM, ROW_HEIGHT, SIZE_COLUMN};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

impl Root {
    pub(super) fn large_files_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let loading = self.large.phase == Phase::Loading;
        let mut sizes = kit::segments(
            "min-size",
            tr("A partir de", "At least", "A partir de"),
            theme,
        );
        for size in LARGE_SIZES {
            sizes = sizes.child(
                kit::segment(
                    SharedString::from(format!("min-{size}")),
                    i18n::bytes(size),
                    self.large.min_size == size,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_large_min(size, cx))),
            );
        }
        let search_label = if self.large.phase == Phase::Loaded {
            tr("Buscar de novo", "Search again", "Buscar de nuevo")
        } else {
            tr("Buscar", "Search", "Buscar")
        };
        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(kit::page_header(
                tr("Arquivos grandes", "Large files", "Archivos grandes"),
                tr(
                    "Arquivos grandes na sua pasta pessoal. O que está em Nunca apagar aparece com cadeado e não pode ser movido.",
                    "Large files in your home folder. Anything in Never delete shows a lock and can't be moved.", "Archivos grandes en tu carpeta personal. Lo que está en Nunca borrar aparece con un candado y no se puede mover.",
                ),
                theme,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S))
                    .child(sizes)
                    .child(
                        kit::button("find-large", search_label, Kind::Secondary, !loading, theme)
                            .when(!loading, |b| {
                                b.on_click(cx.listener(|this, _, _, cx| this.find_large(cx)))
                            }),
                    ),
            );

        let body = if self.large.items.is_empty() || loading {
            let message = kit::state_message(theme);
            match self.large.phase {
                Phase::Loading => message.child(kit::spinner("large-spinner", theme)).child(
                    div()
                        .max_w(px(480.0))
                        .font_family(theme.mono.clone())
                        .text_size(px(text_size::CALLOUT))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis_middle()
                        .child(if self.large.progress.is_empty() {
                            tr("Procurando…", "Looking…", "Buscando…")
                        } else {
                            self.large.progress.clone()
                        }),
                ),
                Phase::Failed => message
                    .child(div().text_color(theme.text).child(tr(
                        "Não deu para terminar a busca.",
                        "The search didn't finish.",
                        "No se pudo terminar la búsqueda.",
                    )))
                    .child(
                        kit::button(
                            "retry-large",
                            tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                            Kind::Secondary,
                            true,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.find_large(cx))),
                    ),
                Phase::Idle => message.child(tr(
                    "Escolha o tamanho mínimo e busque.",
                    "Pick the minimum size and search.",
                    "Elige el tamaño mínimo y busca.",
                )),
                Phase::Loaded => message.child(tr(
                    "Nenhum arquivo desse tamanho fora das pastas ignoradas.",
                    "No files that large outside the skipped folders.",
                    "Ningún archivo de ese tamaño fuera de las carpetas omitidas.",
                )),
            }
            .into_any_element()
        } else {
            uniform_list(
                "large-files",
                self.large.items.len(),
                cx.processor(|this, range: Range<usize>, _window: &mut Window, cx| {
                    let theme = Theme::get(cx).clone();
                    let items: Vec<LargeFile> =
                        this.large.items[range.start.min(this.large.items.len())
                            ..range.end.min(this.large.items.len())]
                            .to_vec();
                    items
                        .iter()
                        .map(|file| this.large_row(file, &theme, cx).into_any_element())
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .pb(px(BAR_ROOM))
            .into_any_element()
        };

        let (chosen, chosen_size) = self.chosen_large();
        let bar = (self.large.phase == Phase::Loaded && !self.large.items.is_empty()).then(|| {
            self.action_bar(
                format!("{} · {}", i18n::selected(chosen), i18n::bytes(chosen_size)),
                None,
                chosen > 0 && !self.trashing,
                Confirm::LargeFiles,
                theme,
                cx,
            )
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .child(header)
            .child(body)
            .children(bar)
    }

    fn large_row(
        &self,
        file: &LargeFile,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let checked = self.large.selected.contains(&file.path) && !file.protected;
        let path = file.path.clone();
        let shown = crate::settings::tilde(std::path::Path::new(&file.path));
        div()
            .id(SharedString::from(format!("large:{}", file.path)))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .child(
                kit::checkbox(
                    SharedString::from(format!("large-check:{}", file.path)),
                    checked,
                    !file.protected,
                    file.name.clone(),
                    theme,
                )
                .when(!file.protected, |c| {
                    c.on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, _, cx| this.set_large_selected(&path, !checked, cx)
                    }))
                }),
            )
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
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(file.name.clone()),
                    )
                    .child(
                        div()
                            .font_family(theme.mono.clone())
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(shown),
                    ),
            )
            .when(file.protected, |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("lock:{}", file.path)))
                        .role(gpui::Role::Image)
                        .aria_label(tr("Protegido", "Protected", "Protegido"))
                        .child(kit::icon(Icon::Lock, 14.0, theme.text_secondary)),
                )
            })
            .child(
                div()
                    .flex_none()
                    .text_size(px(text_size::CAPTION))
                    .text_color(theme.text_secondary)
                    .child(if file.age_days < 9_999 {
                        i18n::age(file.age_days)
                    } else {
                        String::new()
                    }),
            )
            .child(
                div()
                    .w(px(SIZE_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::bytes(file.size)),
            )
            .child(
                kit::icon_button(
                    SharedString::from(format!("large-reveal:{}", file.path)),
                    Icon::Folder,
                    tr(
                        &format!("Mostrar {} na pasta", file.name),
                        &format!("Show {} in its folder", file.name),
                        &format!("Mostrar {} en su carpeta", file.name),
                    ),
                    theme,
                )
                .on_click(
                    cx.listener(move |_, _, _, cx| cx.reveal_path(std::path::Path::new(&path))),
                ),
            )
    }
}
