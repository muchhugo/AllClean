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
            .child(
                kit::page_header(
                    Icon::FileLarge,
                    theme.brand,
                    tr("Arquivos grandes", "Large files", "Archivos grandes"),
                    tr(
                        "Arquivos grandes na sua pasta pessoal. O que está em Nunca apagar aparece com cadeado e não pode ser movido.",
                        "Large files in your home folder. Anything in Never delete shows a lock and can't be moved.", "Archivos grandes en tu carpeta personal. Lo que está en Nunca borrar aparece con un candado y no se puede mover.",
                    ),
                    theme,
                )
                .child(
                    kit::controls_row().child(sizes).child(
                        kit::button_with_icon(
                            "find-large",
                            Icon::Search,
                            search_label,
                            Kind::Secondary,
                            !loading,
                            theme,
                        )
                        .when(!loading, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.find_large(cx)))
                        }),
                    ),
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
                    .child(kit::state_icon(Icon::Alert, theme.warning))
                    .child(kit::state_title(
                        tr(
                            "Não deu para terminar a busca.",
                            "The search didn't finish.",
                            "No se pudo terminar la búsqueda.",
                        ),
                        theme,
                    ))
                    .child(kit::state_action(
                        kit::button(
                            "retry-large",
                            tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                            Kind::Secondary,
                            true,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.find_large(cx))),
                    )),
                Phase::Idle => message
                    .child(kit::state_icon(Icon::FileLarge, theme.brand))
                    .child(kit::state_title(
                        tr(
                            "Encontre o que ocupa mais espaço",
                            "Find what takes the most space",
                            "Encuentra lo que más espacio ocupa",
                        ),
                        theme,
                    ))
                    .child(kit::state_detail(tr(
                        "Escolha o tamanho mínimo lá em cima. A busca olha a sua pasta pessoal e não mexe em nada.",
                        "Pick the minimum size above. The search looks through your home folder and changes nothing.",
                        "Elige el tamaño mínimo arriba. La búsqueda revisa tu carpeta personal y no cambia nada.",
                    )))
                    .child(kit::state_action(
                        kit::button_with_icon(
                            "find-large-now",
                            Icon::Search,
                            tr(
                                &format!("Buscar a partir de {}", i18n::bytes(self.large.min_size)),
                                &format!("Find files over {}", i18n::bytes(self.large.min_size)),
                                &format!("Buscar desde {}", i18n::bytes(self.large.min_size)),
                            ),
                            Kind::Primary,
                            true,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.find_large(cx))),
                    )),
                Phase::Loaded => message
                    .child(kit::state_brush(theme))
                    .child(kit::state_title(
                        tr(
                            "Nenhum arquivo desse tamanho",
                            "No files that large",
                            "Ningún archivo de ese tamaño",
                        ),
                        theme,
                    ))
                    .child(kit::state_detail(tr(
                        "Nada desse tamanho fora das pastas ignoradas.",
                        "Nothing that large outside the skipped folders.",
                        "Nada de ese tamaño fuera de las carpetas omitidas.",
                    ))),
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
                Some(self.cleanup_hint()),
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
            .child(kit::divider(theme))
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
        let hover = theme.text.opacity(0.035);
        div()
            .id(SharedString::from(format!("large:{}", file.path)))
            .w_full()
            .h(px(ROW_HEIGHT))
            .hover(move |s| s.bg(hover))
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
