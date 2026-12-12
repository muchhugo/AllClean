//! Large files in the home folder or on another disk, filtered by size, age and kind.
//! Anything on the never-delete list shows a lock.

use std::ops::Range;

use allclean_engine::{Category, FileKind, LargeFile};
use gpui::{
    AnyElement, Context, FontWeight, Hsla, IntoElement, SharedString, Window, div, prelude::*, px,
    uniform_list,
};

use crate::app::{Confirm, Phase, Root};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::tools::large_files::{AGES, SIZES, Sort};
use crate::ui::category::{BAR_ROOM, ROW_HEIGHT, SIZE_COLUMN};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

/// Side of the kind picture on each row.
const KIND_ICON: f32 = 28.0;

impl Root {
    pub(super) fn large_files_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
                        "Os maiores arquivos de um disco. O que está em Nunca apagar aparece com cadeado e fica onde está.",
                        "The biggest files on a disk. Anything in Never delete shows a lock and stays where it is.",
                        "Los archivos más grandes de un disco. Lo que está en Nunca borrar aparece con candado y se queda donde está.",
                    ),
                    theme,
                )
                .child(self.disk_picker(
                    "large-disk",
                    &self.large.place,
                    true,
                    |this, place, cx| this.set_large_place(place, cx),
                    theme,
                    cx,
                ))
                .child(self.large_search_controls(theme, cx))
                .children(self.large_result_controls(theme, cx)),
            );

        let visible = self.large.visible().len();
        let loading = self.large.phase == Phase::Loading;
        let body = if visible == 0 || loading {
            self.large_state(theme, cx).into_any_element()
        } else {
            uniform_list(
                "large-files",
                visible,
                cx.processor(|this, range: Range<usize>, _window: &mut Window, cx| {
                    let theme = Theme::get(cx).clone();
                    let files: Vec<LargeFile> = {
                        let shown = this.large.visible();
                        shown[range.start.min(shown.len())..range.end.min(shown.len())]
                            .iter()
                            .map(|f| (*f).clone())
                            .collect()
                    };
                    files
                        .iter()
                        .map(|file| this.large_row(file, &theme, cx).into_any_element())
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .pb(px(BAR_ROOM))
            .into_any_element()
        };

        let (chosen, chosen_size) = self.large.chosen_total();
        let bar = (self.large.phase == Phase::Loaded && visible > 0).then(|| {
            self.action_bar(
                i18n::selected_size(chosen, chosen_size),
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

    /// Minimum size, age and the search button.
    fn large_search_controls(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sizes = kit::segments("min-size", tr("Tamanho", "Size", "Tamaño"), theme);
        for size in SIZES {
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
        let mut ages = kit::segments(
            "min-age",
            tr("Sem uso há", "Unused for", "Sin usar desde hace"),
            theme,
        );
        for age in AGES {
            ages = ages.child(
                kit::segment(
                    SharedString::from(format!("age-{}", age.unwrap_or(0))),
                    age_label(age),
                    self.large.min_age == age,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_large_age(age, cx))),
            );
        }
        let loading = self.large.phase == Phase::Loading;
        kit::controls_row()
            .items_end()
            .child(kit::labeled(
                tr("A partir de", "At least", "A partir de"),
                sizes,
                theme,
            ))
            .child(kit::labeled(
                tr("Sem uso há", "Unused for", "Sin usar desde hace"),
                ages,
                theme,
            ))
            .child(div().flex_1())
            // Before the first search the page's own button starts it; one is enough.
            .when(self.large.phase != Phase::Idle, |row| {
                row.child(
                    kit::button_with_icon(
                        "find-large",
                        Icon::Search,
                        tr("Buscar de novo", "Search again", "Buscar de nuevo"),
                        Kind::Secondary,
                        !loading,
                        theme,
                    )
                    .when(!loading, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.find_large(cx)))
                    }),
                )
            })
    }

    /// Kind chips, order and select all, once there are files to show.
    fn large_result_controls(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.large.phase != Phase::Loaded || self.large.items.is_empty() {
            return None;
        }
        let total = self.large.items.len();
        let mut kinds = kit::segments("kinds", tr("Tipo", "Kind", "Tipo"), theme)
            .flex_wrap()
            .max_w_full()
            .child(
                kit::segment(
                    "kind-all",
                    tr(
                        &format!("Todos ({total})"),
                        &format!("All ({total})"),
                        &format!("Todos ({total})"),
                    ),
                    self.large.kind.is_none(),
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.set_large_kind(None, cx))),
            );
        for (kind, count) in self.large.kinds() {
            let (glyph, title, tint) = kind_style(kind, theme);
            kinds = kinds.child(
                kit::segment_with_icon(
                    SharedString::from(format!("kind-{kind:?}")),
                    glyph,
                    tint,
                    format!("{title} ({count})"),
                    self.large.kind == Some(kind),
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_large_kind(Some(kind), cx))),
            );
        }
        let sort_chip = |id: &'static str, label: String, sort: Sort, cx: &mut Context<Self>| {
            kit::segment(id, label, self.large.sort == sort, theme)
                .on_click(cx.listener(move |this, _, _, cx| this.set_large_sort(sort, cx)))
        };
        let sorts = kit::segments("sort", tr("Ordenar por", "Sort by", "Ordenar por"), theme)
            .child(sort_chip(
                "sort-size",
                tr("Maiores", "Biggest", "Más grandes"),
                Sort::Size,
                cx,
            ))
            .child(sort_chip(
                "sort-date",
                tr("Mais antigos", "Oldest", "Más antiguos"),
                Sort::Date,
                cx,
            ));
        let selectable = self.large.selectable();
        let all_on =
            !selectable.is_empty() && selectable.iter().all(|p| self.large.selected.contains(p));
        let select_all = (!selectable.is_empty()).then(|| {
            kit::button(
                "large-select-all",
                if all_on {
                    tr("Desmarcar todos", "Deselect all", "Desmarcar todo")
                } else {
                    tr("Marcar todos", "Select all", "Marcar todo")
                },
                Kind::Secondary,
                true,
                theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_all_large(selectable.clone(), !all_on, cx)
            }))
        });
        Some(
            kit::controls_row()
                .child(kinds)
                .child(div().flex_1())
                .child(sorts)
                .children(select_all)
                .into_any_element(),
        )
    }

    /// Loading, failed, empty and before-the-first-search messages.
    fn large_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let message = kit::state_message(theme);
        match self.large.phase {
            Phase::Loading => message
                .child(kit::spinner("large-spinner", theme))
                .child(kit::progress_line(
                    if self.large.progress.is_empty() {
                        tr("Procurando…", "Looking…", "Buscando…")
                    } else {
                        self.large.progress.clone()
                    },
                    theme,
                )),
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
                    "Escolha o disco e o tamanho lá em cima. A busca só olha, não mexe em nada.",
                    "Pick the disk and the size above. The search only looks and changes nothing.",
                    "Elige el disco y el tamaño arriba. La búsqueda solo mira y no cambia nada.",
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
                .child(kit::state_detail(if self.large.min_age.is_some() {
                    tr(
                        "Nada desse tamanho parado há tanto tempo. Tente um tamanho menor ou outro período.",
                        "Nothing that large left alone that long. Try a smaller size or another period.",
                        "Nada de ese tamaño sin usar tanto tiempo. Prueba un tamaño menor u otro periodo.",
                    )
                } else {
                    tr(
                        "Nada desse tamanho fora das pastas ignoradas.",
                        "Nothing that large outside the skipped folders.",
                        "Nada de ese tamaño fuera de las carpetas omitidas.",
                    )
                })),
        }
    }

    fn large_row(
        &self,
        file: &LargeFile,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let checked = self.large.selected.contains(&file.path) && !file.protected;
        let path = file.path.clone();
        let row_path = file.path.clone();
        let shown = crate::settings::tilde(std::path::Path::new(&file.path));
        let (glyph, _, tint) = kind_style(file.kind, theme);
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
            .when(!file.protected, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_large_selected(&row_path, !checked, cx)
                    }))
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("large-check:{}", file.path)),
                    checked,
                    !file.protected,
                    file.name.clone(),
                    theme,
                )
                .when(!file.protected, |c| {
                    c.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_large_selected(&path, !checked, cx)
                    }))
                }),
            )
            .child(kit::icon_tile(glyph, tint, KIND_ICON))
            .child(kit::name_and_path(file.name.clone(), shown, theme))
            .when(file.protected, |d| {
                d.child(kit::lock_badge(&file.path, theme))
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
            .child(self.reveal_button(&file.path, &file.name, theme, cx))
    }
}

fn age_label(age: Option<u32>) -> String {
    match age {
        None => tr("Qualquer", "Any", "Cualquiera"),
        Some(90) => tr("3 meses", "3 months", "3 meses"),
        Some(180) => tr("6 meses", "6 months", "6 meses"),
        Some(_) => tr("1 ano", "1 year", "1 año"),
    }
}

/// The icon, name and color of a kind of file. The colors come from the category palette.
pub(super) fn kind_style(kind: FileKind, theme: &Theme) -> (Icon, String, Hsla) {
    match kind {
        FileKind::Video => (
            Icon::Video,
            tr("Vídeos", "Videos", "Videos"),
            theme.tint(Category::OldFiles),
        ),
        FileKind::Image => (
            Icon::Image,
            tr("Imagens", "Images", "Imágenes"),
            theme.tint(Category::Orphans),
        ),
        FileKind::Audio => (
            Icon::Music,
            tr("Áudio", "Audio", "Audio"),
            theme.tint(Category::Ai),
        ),
        FileKind::Archive => (
            Icon::Archive,
            tr("Compactados", "Archives", "Comprimidos"),
            theme.tint(Category::Developer),
        ),
        FileKind::DiskImage => (
            Icon::Disc,
            tr("Imagens de disco", "Disk images", "Imágenes de disco"),
            theme.tint(Category::Browsers),
        ),
        FileKind::Document => (
            Icon::FileText,
            tr("Documentos", "Documents", "Documentos"),
            theme.brand,
        ),
        FileKind::AppOrInstaller => (
            Icon::Package,
            tr(
                "Apps e instaladores",
                "Apps and installers",
                "Apps e instaladores",
            ),
            theme.brand_deep,
        ),
        FileKind::Other => (
            Icon::File,
            tr("Outros", "Other", "Otros"),
            theme.text_secondary,
        ),
    }
}
