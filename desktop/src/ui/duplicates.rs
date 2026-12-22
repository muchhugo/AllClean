//! Duplicates: groups of identical files, the ones that waste the most space first.
//! The copy suggested to keep is marked, and nothing is ticked until the person chooses.

use std::ops::Range;

use allclean_engine::{Category, DuplicateFile, DuplicateGroup};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px,
    uniform_list,
};

use crate::app::{Confirm, Phase, Root};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::tools::duplicates::{MIN_SIZES, Row, copies_label, keep_rule};
use crate::ui::category::{BAR_ROOM, ROW_HEIGHT};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

/// How far a copy sits in from its group's heading.
const COPY_INDENT: f32 = 44.0;

impl Root {
    pub(super) fn duplicates_page(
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
                    Icon::Copy,
                    theme.tint(Category::Ai),
                    tr("Duplicados", "Duplicates", "Duplicados"),
                    tr(
                        "Arquivos iguais byte a byte. Você escolhe quais cópias saem, e uma de cada sempre fica.",
                        "Files identical byte for byte. You pick which copies go, and one of each always stays.",
                        "Archivos idénticos byte a byte. Tú eliges qué copias se van, y una de cada uno siempre se queda.",
                    ),
                    theme,
                )
                .child(self.disk_picker(
                    "dupes-disk",
                    &self.dupes.place,
                    true,
                    |this, place, cx| this.set_dupes_place(place, cx),
                    theme,
                    cx,
                ))
                .child(self.dupes_search_controls(theme, cx))
                .children(self.dupes_result_controls(theme, cx)),
            );

        let rows = self.dupes.rows();
        let body = if rows.is_empty() || self.dupes.phase == Phase::Loading {
            self.dupes_state(theme, cx).into_any_element()
        } else {
            uniform_list(
                "duplicates",
                rows.len(),
                cx.processor(|this, range: Range<usize>, _window: &mut Window, cx| {
                    let theme = Theme::get(cx).clone();
                    let rows = this.dupes.rows();
                    rows[range.start.min(rows.len())..range.end.min(rows.len())]
                        .iter()
                        .map(|row| this.dupes_row(*row, &theme, cx))
                        .collect::<Vec<_>>()
                }),
            )
            .flex_1()
            .pb(px(BAR_ROOM))
            .into_any_element()
        };

        let (chosen, chosen_size) = self.dupes.chosen_total();
        let bar = (self.dupes.phase == Phase::Loaded && !rows.is_empty()).then(|| {
            self.action_bar(
                i18n::selected_size(chosen, chosen_size),
                Some(self.cleanup_hint()),
                chosen > 0 && !self.trashing,
                Confirm::Duplicates,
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

    fn dupes_search_controls(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut sizes = kit::segments("dupes-min", tr("Tamanho", "Size", "Tamaño"), theme);
        for size in MIN_SIZES {
            sizes = sizes.child(
                kit::segment(
                    SharedString::from(format!("dupes-min-{size}")),
                    i18n::bytes(size),
                    self.dupes.min_size == size,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_dupes_min(size, cx))),
            );
        }
        let loading = self.dupes.phase == Phase::Loading;
        kit::controls_row()
            .items_end()
            .child(kit::labeled(
                tr("A partir de", "At least", "A partir de"),
                sizes,
                theme,
            ))
            .child(div().flex_1())
            // Before the first search the page's own button starts it; one is enough.
            .when(self.dupes.phase != Phase::Idle, |row| {
                row.child(
                    kit::button_with_icon(
                        "find-dupes",
                        Icon::Search,
                        tr("Buscar de novo", "Search again", "Buscar de nuevo"),
                        Kind::Secondary,
                        !loading,
                        theme,
                    )
                    .when(!loading, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.find_dupes(cx)))
                    }),
                )
            })
    }

    /// What was found and the helpers that tick every group at once.
    fn dupes_result_controls(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.dupes.phase != Phase::Loaded || self.dupes.groups.is_empty() {
            return None;
        }
        let groups = i18n::count(
            self.dupes.groups.len(),
            ("grupo", "grupos"),
            ("group", "groups"),
            ("grupo", "grupos"),
        );
        let wasted = i18n::bytes(self.dupes.wasted());
        let mut summary = tr(
            &format!("{groups} de arquivos iguais. As cópias extras ocupam {wasted}."),
            &format!("{groups} of identical files. The extra copies take {wasted}."),
            &format!("{groups} de archivos idénticos. Las copias extra ocupan {wasted}."),
        );
        if self.dupes.truncated {
            summary.push_str(&tr(
                " Mostrando os que mais ocupam.",
                " Showing the ones that take the most.",
                " Se muestran los que más ocupan.",
            ));
        }
        if let Some(note) = shared_copies_note() {
            summary.push(' ');
            summary.push_str(&note);
        }
        let any_chosen = !self.dupes.selected.is_empty();
        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(space::S))
                .child(
                    kit::controls_row()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(240.0))
                                .text_size(px(text_size::CALLOUT))
                                .text_color(theme.text_secondary)
                                .child(summary),
                        )
                        .child(
                            kit::button(
                                "dupes-clear",
                                tr("Limpar seleção", "Clear selection", "Borrar selección"),
                                Kind::Secondary,
                                any_chosen,
                                theme,
                            )
                            .when(any_chosen, |b| {
                                b.on_click(
                                    cx.listener(|this, _, _, cx| this.choose_all_dupes(false, cx)),
                                )
                            }),
                        )
                        .child(
                            kit::button_with_icon(
                                "dupes-all",
                                Icon::Check,
                                tr(
                                    "Marcar só as cópias",
                                    "Select only the copies",
                                    "Marcar solo las copias",
                                ),
                                Kind::Secondary,
                                true,
                                theme,
                            )
                            .on_click(
                                cx.listener(|this, _, _, cx| this.choose_all_dupes(true, cx)),
                            ),
                        ),
                )
                .child(kit::footnote(keep_rule(), theme))
                .into_any_element(),
        )
    }

    fn dupes_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let message = kit::state_message(theme);
        match self.dupes.phase {
            Phase::Loading => message
                .child(kit::spinner("dupes-spinner", theme))
                .child(kit::state_title(
                    tr(
                        "Comparando arquivos…",
                        "Comparing files…",
                        "Comparando archivos…",
                    ),
                    theme,
                ))
                .child(kit::progress_line(self.dupes.progress.clone(), theme))
                .child(kit::state_action(
                    kit::button(
                        "cancel-dupes",
                        tr("Cancelar", "Cancel", "Cancelar"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .aria_keyshortcuts("Escape")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_dupes(cx))),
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
                        "retry-dupes",
                        tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.find_dupes(cx))),
                )),
            Phase::Loaded => message
                .child(kit::state_brush(theme))
                .child(kit::state_title(
                    tr(
                        "Nenhum arquivo repetido",
                        "No duplicate files",
                        "Ningún archivo repetido",
                    ),
                    theme,
                ))
                .child(kit::state_detail(tr(
                    "Nada desse tamanho aparece mais de uma vez.",
                    "Nothing that size shows up more than once.",
                    "Nada de ese tamaño aparece más de una vez.",
                ))),
            Phase::Idle => message
                .child(kit::state_icon(Icon::Copy, theme.tint(Category::Ai)))
                .child(kit::state_title(
                    tr(
                        "Ache arquivos repetidos",
                        "Find repeated files",
                        "Encuentra archivos repetidos",
                    ),
                    theme,
                ))
                .child(kit::state_detail(tr(
                    "A busca compara o conteúdo de cada arquivo. Ela só olha, não mexe em nada.",
                    "The search compares what is inside each file. It only looks and changes nothing.",
                    "La búsqueda compara el contenido de cada archivo. Solo mira y no cambia nada.",
                )))
                .child(kit::state_action(
                    kit::button_with_icon(
                        "find-dupes-now",
                        Icon::Search,
                        tr("Buscar agora", "Search now", "Buscar ahora"),
                        Kind::Primary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.find_dupes(cx))),
                )),
        }
    }

    fn dupes_row(&self, row: Row, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::Group(g) => match self.dupes.groups.get(g) {
                Some(group) => self.group_heading(g, group, theme, cx).into_any_element(),
                None => div().into_any_element(),
            },
            Row::Copy(g, f) => match self
                .dupes
                .groups
                .get(g)
                .and_then(|gr| gr.files.get(f).map(|file| (gr, file)))
            {
                Some((group, file)) => self
                    .copy_row(g, f, group, file, theme, cx)
                    .into_any_element(),
                None => div().into_any_element(),
            },
        }
    }

    fn group_heading(
        &self,
        index: usize,
        group: &DuplicateGroup,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = group
            .files
            .first()
            .map(|f| f.name.clone())
            .unwrap_or_default();
        let detail = tr(
            &format!(
                "{} · {} sobrando",
                copies_label(group.files.len(), &i18n::bytes(group.size)),
                i18n::bytes(group.wasted)
            ),
            &format!(
                "{} · {} extra",
                copies_label(group.files.len(), &i18n::bytes(group.size)),
                i18n::bytes(group.wasted)
            ),
            &format!(
                "{} · {} de sobra",
                copies_label(group.files.len(), &i18n::bytes(group.size)),
                i18n::bytes(group.wasted)
            ),
        );
        let has_choice = self.dupes.group_has_choice(index);
        div()
            .id(SharedString::from(format!("group-{index}")))
            .w_full()
            .h(px(ROW_HEIGHT))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .bg(theme.text.opacity(0.03))
            .border_t_1()
            .border_color(theme.separator)
            .child(kit::icon_tile(Icon::Copy, theme.tint(Category::Ai), 28.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .child(detail),
                    ),
            )
            .child(
                kit::button(
                    SharedString::from(format!("group-pick-{index}")),
                    if has_choice {
                        tr("Desmarcar", "Deselect", "Desmarcar")
                    } else {
                        tr("Marcar cópias", "Select copies", "Marcar copias")
                    },
                    Kind::Secondary,
                    true,
                    theme,
                )
                .h(px(kit::CONTROL_HEIGHT - space::S))
                .text_size(px(text_size::CALLOUT))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_dupe_group(index, cx))),
            )
    }

    fn copy_row(
        &self,
        g: usize,
        f: usize,
        group: &DuplicateGroup,
        file: &DuplicateFile,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let checked = self.dupes.selected.contains(&file.path);
        let enabled = self.dupes.can_toggle(group, file);
        let shown = crate::settings::tilde(std::path::Path::new(&file.path));
        let hover = theme.text.opacity(0.035);
        div()
            .id(SharedString::from(format!("copy:{}", file.path)))
            .w_full()
            .h(px(ROW_HEIGHT))
            .hover(move |s| s.bg(hover))
            .pl(px(space::XL + COPY_INDENT))
            .pr(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .when(enabled, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_dupe(g, f, cx)))
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("copy-check:{}", file.path)),
                    checked,
                    enabled,
                    file.name.clone(),
                    theme,
                )
                .when(enabled, |c| {
                    c.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_dupe(g, f, cx)
                    }))
                }),
            )
            .child(kit::name_and_path(file.name.clone(), shown, theme))
            .when(file.keep, |d| {
                d.child(kit::tag(tr("manter", "keep", "conservar"), theme.brand))
            })
            .when(file.protected, |d| {
                d.child(kit::lock_badge(&file.path, theme))
            })
            .child(
                div()
                    .flex_none()
                    .text_size(px(text_size::CAPTION))
                    .text_color(theme.text_secondary)
                    .children(file.modified.map(i18n::date)),
            )
            .child(self.reveal_button(&file.path, &file.name, theme, cx))
    }
}

/// Linux file systems like Btrfs and XFS can make a copy that shares its blocks with the
/// original (`cp --reflink`). AllClean can't tell those apart there, so the page says it.
fn shared_copies_note() -> Option<String> {
    cfg!(target_os = "linux").then(|| {
        tr(
            "Cópias feitas com reflink (cp --reflink no Btrfs ou XFS) dividem o espaço com o original, então apagar essas libera menos.",
            "Copies made with reflink (cp --reflink on Btrfs or XFS) share space with the original, so removing them frees less.",
            "Las copias hechas con reflink (cp --reflink en Btrfs o XFS) comparten espacio con el original, así que borrarlas libera menos.",
        )
    })
}
