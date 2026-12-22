//! One category: filter chips, search, the item list and the floating action bar.

use std::ops::Range;

use allclean_engine::{Category, Item, TagKind};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Role, SharedString, Window, div, img, prelude::*,
    px, uniform_list,
};

use crate::app::{
    Confirm, Filter, Root, category_icon, category_subtitle, category_title, file_manager,
    trash_name,
};
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::tools::admin_clean;
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

pub const ROW_HEIGHT: f32 = 52.0;
/// Side of the app picture on each row.
const ITEM_ICON: f32 = 28.0;
/// Width of the search field above a list.
const SEARCH_WIDTH: f32 = 260.0;
pub const SIZE_COLUMN: f32 = 86.0;
/// Room under the list so the floating bar never covers the last row.
pub const BAR_ROOM: f32 = 84.0;

impl Root {
    pub(super) fn category_page(
        &self,
        category: Category,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let visible = self.visible_items(category, cx);
        let all: Vec<&Item> = self.items_in(category).collect();
        let choosable: Vec<&Item> = visible.iter().filter(|i| !i.read_only).collect();
        let all_on =
            !choosable.is_empty() && choosable.iter().all(|i| self.selected.contains(&i.path));
        let has_old = all.iter().any(|i| i.tag_kind == TagKind::Old);
        let has_gone = all.iter().any(|i| i.tag_kind == TagKind::Gone);
        let visible_paths: Vec<String> = choosable.iter().map(|i| i.path.clone()).collect();
        let has_read_only = all.iter().any(|i| i.read_only);

        let select_all = (!choosable.is_empty()).then(|| {
            kit::button(
                "select-all",
                if all_on {
                    tr("Desmarcar todos", "Deselect all", "Desmarcar todo")
                } else {
                    tr("Marcar todos", "Select all", "Marcar todo")
                },
                Kind::Secondary,
                true,
                theme,
            )
            .on_click(
                cx.listener(move |this, _, _, cx| this.set_all(visible_paths.clone(), !all_on, cx)),
            )
        });

        let filter_chip =
            |id: &'static str, label: String, filter: Filter, cx: &mut Context<Self>| {
                kit::segment(id, label, self.filter == filter, theme).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.filter = filter;
                        cx.notify();
                    },
                ))
            };
        let chips = (has_old || has_gone).then(|| {
            let mut chips = kit::segments("filters", tr("Mostrar", "Show", "Mostrar"), theme)
                .child(filter_chip(
                    "filter-all",
                    tr(
                        &format!("Todos ({})", all.len()),
                        &format!("All ({})", all.len()),
                        &format!("Todos ({})", all.len()),
                    ),
                    Filter::All,
                    cx,
                ));
            if has_old {
                chips = chips.child(filter_chip(
                    "filter-old",
                    tr(
                        "Sem uso há tempo",
                        "Unused for a while",
                        "Sin usar desde hace tiempo",
                    ),
                    Filter::Unused,
                    cx,
                ));
            }
            if has_gone {
                chips = chips.child(filter_chip(
                    "filter-gone",
                    tr(
                        "De apps removidos",
                        "From removed apps",
                        "De apps eliminadas",
                    ),
                    Filter::Removed,
                    cx,
                ));
            }
            chips
        });

        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .child(
                kit::page_header(
                    category_icon(category),
                    theme.tint(category),
                    category_title(category),
                    category_subtitle(category),
                    theme,
                )
                .child(
                    kit::controls_row()
                        .child(div().w(px(SEARCH_WIDTH)).child(self.search.clone()))
                        .children(chips)
                        .child(div().flex_1())
                        .children(select_all),
                )
                .when(category == Category::Orphans && !all.is_empty(), |header| {
                    header.child(orphans_note(has_read_only, theme))
                }),
            );

        let body = if visible.is_empty() {
            let query = self.search.read(cx).text().to_string();
            let message = kit::state_message(theme);
            if self.scanning {
                message
                    .child(kit::spinner("category-spinner", theme))
                    .child(kit::state_title(
                        tr("Analisando…", "Scanning…", "Analizando…"),
                        theme,
                    ))
                    .into_any_element()
            } else if self.never_scanned() {
                message
                    .child(kit::state_brush(theme))
                    .child(kit::state_title(
                        tr("Ainda sem análise", "Not scanned yet", "Aún sin analizar"),
                        theme,
                    ))
                    .child(kit::state_detail(tr(
                        "Analise o computador para ver o que esta categoria encontra.",
                        "Scan this computer to see what this category finds.",
                        "Analiza este equipo para ver lo que encuentra esta categoría.",
                    )))
                    .child(kit::state_action(
                        kit::button_with_icon(
                            "category-scan",
                            Icon::Search,
                            tr("Analisar agora", "Scan now", "Analizar ahora"),
                            kit::Kind::Primary,
                            true,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.scan(cx))),
                    ))
                    .into_any_element()
            } else if !query.is_empty() {
                message
                    .child(kit::state_icon(Icon::Search, theme.text_secondary))
                    .child(kit::state_title(
                        tr(
                            &format!("Nenhum item com “{query}”."),
                            &format!("No items match “{query}”."),
                            &format!("Ningún elemento coincide con “{query}”."),
                        ),
                        theme,
                    ))
                    .into_any_element()
            } else {
                message
                    .child(kit::state_brush(theme))
                    .child(kit::state_title(
                        tr(
                            "Nada para limpar aqui",
                            "Nothing to clean here",
                            "Nada que limpiar aquí",
                        ),
                        theme,
                    ))
                    .child(kit::state_detail(tr(
                        "Nenhum item encontrado nesta categoria.",
                        "No items found in this category.",
                        "No se encontraron elementos en esta categoría.",
                    )))
                    .into_any_element()
            }
        } else {
            let count = visible.len();
            uniform_list(
                "items",
                count,
                cx.processor(move |this, range: Range<usize>, _window: &mut Window, cx| {
                    let theme = Theme::get(cx).clone();
                    let visible = this.visible_items(category, cx);
                    visible[range.start.min(visible.len())..range.end.min(visible.len())]
                        .iter()
                        .map(|item| this.item_row(item, &theme, cx).into_any_element())
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.list_scroll)
            .flex_1()
            .pb(px(BAR_ROOM))
            .into_any_element()
        };

        let (chosen, chosen_size) = self.chosen_in(category);
        let bar = (!all.is_empty()).then(|| {
            self.action_bar(
                i18n::selected_size(chosen, chosen_size),
                Some(self.cleanup_hint()),
                chosen > 0 && !self.trashing,
                Confirm::Items,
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

    fn item_row(&self, item: &Item, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let choosable = admin_clean::can_be_chosen(item);
        let checked = choosable && self.selected.contains(&item.path);
        let path = item.path.clone();
        let name = item.name.clone();
        let tag_color = match item.tag_kind {
            TagKind::Old => theme.warning,
            TagKind::Gone => theme.brand,
            TagKind::Cache | TagKind::Info => theme.text_secondary,
        };
        let shown_path = crate::settings::tilde(std::path::Path::new(&item.path));
        let id = SharedString::from(item.path.clone());
        let hover = theme.text.opacity(0.035);
        div()
            .id(id.clone())
            .w_full()
            .h(px(ROW_HEIGHT))
            .hover(move |s| s.bg(hover))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            // The whole row ticks the box, not only the small square.
            .when(choosable, |row| {
                row.cursor_pointer().on_click(cx.listener({
                    let path = path.clone();
                    move |this, _, _, cx| this.set_selected(&path, !checked, cx)
                }))
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("check:{}", item.path)),
                    checked,
                    choosable,
                    item.name.clone(),
                    theme,
                )
                .when(choosable, |c| {
                    c.on_click(cx.listener({
                        let path = path.clone();
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.set_selected(&path, !checked, cx)
                        }
                    }))
                }),
            )
            .child(self.item_icon(item, theme))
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
                            .child(item.name.clone()),
                    )
                    .child(match &item.note {
                        // A place worth a look says why in place of its path.
                        Some(note) => div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(note.clone()),
                        None => div()
                            .font_family(theme.mono.clone())
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(shown_path),
                    }),
            )
            // A privacy item is only shown while its browser is open: its tag says so.
            .child(if !item.read_only || item.category == Category::Privacy {
                div()
                    .flex_none()
                    .text_size(px(text_size::CAPTION))
                    .text_color(tag_color)
                    .child(item.tag.clone())
            } else {
                admin_hint(choosable, theme)
            })
            .child(
                div()
                    .w(px(SIZE_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(i18n::bytes(item.size)),
            )
            .child(self.reveal_button(&item.path, &item.name, theme, cx))
            .child(
                kit::icon_button(
                    SharedString::from(format!("protect:{}", item.path)),
                    Icon::Shield,
                    tr(
                        &format!("Nunca apagar {name}"),
                        &format!("Never delete {name}"),
                        &format!("Nunca borrar {name}"),
                    ),
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.protect(&path, &name, cx)
                })),
            )
    }

    /// The picture of the app that owns the item, or the item's kind when there is none.
    fn item_icon(&self, item: &Item, theme: &Theme) -> AnyElement {
        let glyph = category_icon(item.category);
        let tint = theme.tint(item.category);
        let generic = move || kit::icon_tile(glyph, tint, ITEM_ICON).into_any_element();
        match item
            .app_icon
            .as_deref()
            .and_then(|path| self.app_icons.get(path))
        {
            Some(source) => img(source)
                .size(px(ITEM_ICON))
                .flex_none()
                .rounded(px(radius::CONTROL - 2.0))
                .with_fallback(generic)
                .into_any_element(),
            None => generic(),
        }
    }

    /// The folder button on a row: shows the item in the file manager.
    pub(super) fn reveal_button(
        &self,
        path: &str,
        name: &str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let target = path.to_string();
        kit::icon_button(
            SharedString::from(format!("reveal:{path}")),
            Icon::Folder,
            tr(
                &format!("Mostrar {name} na pasta"),
                &format!("Show {name} in its folder"),
                &format!("Mostrar {name} en su carpeta"),
            ),
            theme,
        )
        .on_click(cx.listener(move |_, _, _, cx| {
            // Rows that tick on click must not tick when this button is pressed.
            cx.stop_propagation();
            cx.reveal_path(std::path::Path::new(&target))
        }))
    }

    /// One line under the selection count on where cleaned items end up.
    pub(super) fn cleanup_hint(&self) -> String {
        if self.settings.cleanup_mode.is_permanent() {
            return tr(
                "Apaga para sempre. Não dá para desfazer.",
                "Deletes forever. This can't be undone.",
                "Se borra para siempre. No se puede deshacer.",
            );
        }
        tr(
            &format!(
                "Vai para a Lixeira. Dá para restaurar pelo {}.",
                file_manager()
            ),
            &format!(
                "Goes to the {}. You can restore it from the {}.",
                trash_name(),
                file_manager()
            ),
            &format!(
                "Va a la {}. Puedes restaurarlo desde el {}.",
                trash_name(),
                file_manager()
            ),
        )
    }

    /// The bar that floats at the bottom of a list with the count and the cleanup button.
    pub(super) fn action_bar(
        &self,
        summary: String,
        detail: Option<String>,
        enabled: bool,
        confirm: Confirm,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let permanent = self.settings.cleanup_mode.is_permanent();
        let busy = self.trashing.then(|| {
            if permanent {
                tr("Apagando…", "Deleting…", "Borrando…")
            } else {
                tr("Movendo…", "Moving…", "Moviendo…")
            }
        });
        let button = kit::button(
            "move-to-trash",
            if permanent {
                tr(
                    "Apagar para sempre…",
                    "Delete forever…",
                    "Borrar para siempre…",
                )
            } else {
                tr(
                    "Mover à Lixeira…",
                    &format!("Move to {}…", trash_name()),
                    &format!("Mover a la {}…", trash_name()),
                )
            },
            if permanent {
                Kind::Danger
            } else {
                Kind::Primary
            },
            enabled,
            theme,
        )
        .when(enabled, |b| {
            b.on_click(
                cx.listener(move |this, _, window, cx| this.ask_confirm(confirm, window, cx)),
            )
        });
        floating_bar(summary, detail, busy, button.into_any_element(), theme)
    }
}

/// A bar floating at the bottom of a page: a count, a line under it and one action.
/// While `busy` says what is happening, the brush sweeps in place of the action.
pub(super) fn floating_bar(
    summary: String,
    detail: Option<String>,
    busy: Option<String>,
    action: AnyElement,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .absolute()
        .bottom(px(space::L))
        .left(px(space::XL))
        .right(px(space::XL))
        .child(
            kit::floating(theme)
                .occlude()
                .pl(px(space::L))
                .pr(px(space::S))
                .py(px(space::S))
                .flex()
                .items_center()
                .gap(px(space::L))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .id("selection-summary")
                                .role(Role::Status)
                                .aria_label(SharedString::from(summary.clone()))
                                .text_size(px(text_size::SECTION))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(summary),
                        )
                        .when_some(detail, |d, detail| {
                            d.child(
                                div()
                                    .text_size(px(text_size::CAPTION))
                                    .text_color(theme.text_secondary)
                                    .child(detail),
                            )
                        }),
                )
                .child(match busy {
                    Some(busy) => div()
                        .flex()
                        .items_center()
                        .gap(px(space::S))
                        .px(px(space::M))
                        .child(crate::ui::orb::sweeping_brush("trash-brush", 22.0, theme))
                        .child(busy)
                        .into_any_element(),
                    None => action,
                }),
        )
}

/// Over the removed apps list: how folders are matched to apps, and what read-only means.
fn orphans_note(has_read_only: bool, theme: &Theme) -> impl IntoElement {
    let mut text = tr(
        "O AllClean liga cada pasta a um app pelo nome dela. Dê uma olhada antes de mover.",
        "AllClean matches each folder to an app by its name. Take a look before moving.",
        "AllClean relaciona cada carpeta con una app por su nombre. Échale un vistazo antes de mover.",
    );
    if has_read_only {
        text.push(' ');
        text.push_str(&tr(
            "As pastas de todos os usuários aparecem só para você saber: remover essas pede um administrador.",
            "Folders shared by all users are only shown: removing them needs an administrator.",
            "Las carpetas de todos los usuarios solo se muestran: quitarlas necesita un administrador.",
        ));
    }
    kit::panel(theme)
        .w_full()
        .px(px(space::M))
        .py(px(space::S + 2.0))
        .flex()
        .items_center()
        .gap(px(space::S + 2.0))
        .child(kit::icon(Icon::Info, 16.0, theme.brand))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text_size::CAPTION))
                .text_color(theme.text_secondary)
                .child(text),
        )
}

/// In place of the tag on an item outside the person's own places: a lock, and whether a
/// clean asks for the administrator password or can't take it at all.
fn admin_hint(with_password: bool, theme: &Theme) -> gpui::Div {
    let label = if with_password {
        tr(
            "Pede senha de administrador",
            "Asks for the administrator password",
            "Pide la contraseña de administrador",
        )
    } else {
        tr(
            "Pede administrador",
            "Needs an administrator",
            "Necesita administrador",
        )
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(space::XS))
        .text_size(px(text_size::CAPTION))
        .text_color(theme.text_secondary)
        .child(kit::icon(Icon::Lock, 12.0, theme.text_tertiary))
        .child(label)
}
