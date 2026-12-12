//! The disk map: a treemap of the folder on screen, a breadcrumb to go back up and a list
//! of its biggest items to look at or clean.

use allclean_engine::{Category, DiskNode};
use gpui::{
    AnyElement, Context, FontWeight, Hsla, IntoElement, Role, SharedString, canvas, div,
    prelude::*, px, relative,
};

use crate::app::{Confirm, Phase, Root};
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::tools::disk_map::DiskMap;
use crate::ui::category::BAR_ROOM;
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};
use crate::ui::treemap::{self, Rect};

/// Width of the list of biggest items beside the map.
const LIST_WIDTH: f32 = 300.0;
const LIST_ROW: f32 = 46.0;
/// Room a tile needs for its name, and for its size under the name.
const LABEL_MIN: (f32, f32) = (56.0, 22.0);
const SIZE_MIN: (f32, f32) = (64.0, 40.0);
/// Space between tiles.
const TILE_GAP: f32 = 1.5;

impl Root {
    pub(super) fn disk_map_page(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let loading = self.disk_map.phase == Phase::Loading;
        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .child(
                kit::page_header(
                    Icon::LayoutDashboard,
                    theme.tint(Category::Developer),
                    tr("Mapa do disco", "Disk map", "Mapa del disco"),
                    tr(
                        "Veja onde o espaço está. Clique numa pasta para entrar nela.",
                        "See where the space goes. Click a folder to open it.",
                        "Mira dónde está el espacio. Haz clic en una carpeta para entrar.",
                    ),
                    theme,
                )
                .child(
                    kit::controls_row()
                        .child(self.disk_picker(
                            "map-disk",
                            &self.disk_map.place,
                            true,
                            |this, place, cx| this.set_map_place(place, cx),
                            theme,
                            cx,
                        ))
                        .child(div().flex_1())
                        // Before the first map the page's own button starts it; one is enough.
                        .when(self.disk_map.phase != Phase::Idle, |row| {
                            row.child(
                                kit::button_with_icon(
                                    "map-now",
                                    Icon::LayoutDashboard,
                                    tr("Mapear de novo", "Map again", "Mapear de nuevo"),
                                    Kind::Secondary,
                                    !loading,
                                    theme,
                                )
                                .when(!loading, |b| {
                                    b.on_click(cx.listener(|this, _, _, cx| this.map_disk(cx)))
                                }),
                            )
                        }),
                ),
            );

        let body = match (&self.disk_map.phase, self.disk_map.current()) {
            (Phase::Loaded, Some(current)) => self.map_view(current, theme, cx).into_any_element(),
            _ => self.map_state(theme, cx).into_any_element(),
        };
        let (chosen, chosen_size) = self.disk_map.chosen_total();
        let bar = (self.disk_map.phase == Phase::Loaded).then(|| {
            self.action_bar(
                format!("{} · {}", i18n::selected(chosen), i18n::bytes(chosen_size)),
                Some(self.cleanup_hint()),
                chosen > 0 && !self.trashing,
                Confirm::DiskMap,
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

    fn map_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let message = kit::state_message(theme);
        match self.disk_map.phase {
            Phase::Loading => message
                .child(kit::spinner("map-spinner", theme))
                .child(kit::state_title(
                    tr("Mapeando…", "Mapping…", "Mapeando…"),
                    theme,
                ))
                .child(kit::progress_line(self.disk_map.progress.clone(), theme))
                .child(kit::state_action(
                    kit::button(
                        "cancel-map",
                        tr("Cancelar", "Cancel", "Cancelar"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .aria_keyshortcuts("Escape")
                    .on_click(cx.listener(|this, _, _, cx| this.cancel_map(cx))),
                )),
            Phase::Failed => message
                .child(kit::state_icon(Icon::Alert, theme.warning))
                .child(kit::state_title(
                    tr(
                        "Não deu para mapear este disco.",
                        "This disk couldn't be mapped.",
                        "No se pudo mapear este disco.",
                    ),
                    theme,
                ))
                .child(kit::state_action(
                    kit::button(
                        "retry-map",
                        tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.map_disk(cx))),
                )),
            Phase::Idle | Phase::Loaded => message
                .child(kit::state_icon(
                    Icon::LayoutDashboard,
                    theme.tint(Category::Developer),
                ))
                .child(kit::state_title(
                    tr(
                        "Veja para onde foi o espaço",
                        "See where your space went",
                        "Mira adónde se fue el espacio",
                    ),
                    theme,
                ))
                .child(kit::state_detail(tr(
                    "O mapa mostra cada pasta do tamanho que ela ocupa. Ele só olha, não mexe em nada.",
                    "The map draws each folder as big as the space it takes. It only looks and changes nothing.",
                    "El mapa dibuja cada carpeta del tamaño que ocupa. Solo mira y no cambia nada.",
                )))
                .child(kit::state_action(
                    kit::button_with_icon(
                        "map-start",
                        Icon::LayoutDashboard,
                        tr("Mapear agora", "Map now", "Mapear ahora"),
                        Kind::Primary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.map_disk(cx))),
                )),
        }
    }

    /// The map of `current` beside the list of its biggest items.
    fn map_view(
        &self,
        current: &DiskNode,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let children = self.disk_map.shown_children();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .pb(px(BAR_ROOM))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::S))
                    .px(px(space::XL))
                    .pt(px(space::M))
                    .child(self.breadcrumb(theme, cx))
                    .child(self.map_info(current, &children, theme))
                    .child(self.treemap(&children, theme, cx)),
            )
            .child(self.biggest_list(current, &children, theme, cx))
    }

    fn breadcrumb(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let nodes = self.disk_map.path_nodes();
        let last = nodes.len().saturating_sub(1);
        let mut row = div()
            .id("map-breadcrumb")
            .role(Role::Navigation)
            .aria_label(tr("Caminho", "Path", "Ruta"))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(2.0));
        for (depth, node) in nodes.iter().enumerate() {
            let name = if depth == 0 {
                self.disk_map.place_name(&self.volumes)
            } else {
                node.name.clone()
            };
            if depth > 0 {
                row = row.child(kit::icon(Icon::ChevronRight, 14.0, theme.text_tertiary));
            }
            let hover = theme.fill;
            let crumb = div()
                .id(SharedString::from(format!("crumb-{depth}")))
                .px(px(space::XS + 2.0))
                .py(px(2.0))
                .rounded(px(radius::CONTROL - 2.0))
                .text_size(px(text_size::CALLOUT))
                .max_w(px(220.0))
                .truncate()
                .child(name);
            row = row.child(if depth == last {
                crumb.font_weight(FontWeight::SEMIBOLD)
            } else {
                crumb
                    .focusable()
                    .tab_stop(true)
                    .role(Role::Link)
                    .text_color(theme.brand)
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.zoom_to(depth, cx)))
            });
        }
        row
    }

    /// One line about the tile under the pointer, or about the folder on screen.
    fn map_info(&self, current: &DiskNode, children: &[&DiskNode], theme: &Theme) -> AnyElement {
        let hovered = self.disk_map.hovered.and_then(|i| children.get(i));
        let text = match hovered {
            Some(node) => {
                let share = share_text(node.size, current.size);
                let mut line = tr(
                    &format!(
                        "{} · {} · {share} desta pasta",
                        node.name,
                        i18n::bytes(node.size)
                    ),
                    &format!(
                        "{} · {} · {share} of this folder",
                        node.name,
                        i18n::bytes(node.size)
                    ),
                    &format!(
                        "{} · {} · {share} de esta carpeta",
                        node.name,
                        i18n::bytes(node.size)
                    ),
                );
                if node.protected && !node.path.is_empty() {
                    line.push_str(&tr(" · protegido", " · protected", " · protegido"));
                }
                line
            }
            None => tr(
                &format!(
                    "{} no total. Passe o mouse num bloco para ver o que é.",
                    i18n::bytes(current.size)
                ),
                &format!(
                    "{} in all. Point at a block to see what it is.",
                    i18n::bytes(current.size)
                ),
                &format!(
                    "{} en total. Pasa el ratón por un bloque para ver qué es.",
                    i18n::bytes(current.size)
                ),
            ),
        };
        div()
            .id("map-info")
            .role(Role::Status)
            .aria_label(SharedString::from(text.clone()))
            .text_size(px(text_size::CALLOUT))
            .text_color(if hovered.is_some() {
                theme.text
            } else {
                theme.text_secondary
            })
            .truncate()
            .child(text)
            .into_any_element()
    }

    fn treemap(
        &self,
        children: &[&DiskNode],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (width, height) = match self.disk_map.area.get() {
            (w, h) if w > 1.0 && h > 1.0 => (w, h),
            _ => (640.0, 400.0),
        };
        let sizes: Vec<u64> = children.iter().map(|c| c.size).collect();
        let rects = treemap::squarify(&sizes, width, height);
        let area = self.disk_map.area.clone();
        let measure = canvas(
            move |bounds, window, _| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let (w, h) = area.get();
                if (size.0 - w).abs() > 0.5 || (size.1 - h).abs() > 0.5 {
                    area.set(size);
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        let mut map = div()
            .id("treemap")
            .role(Role::Group)
            .aria_label(tr("Mapa do disco", "Disk map", "Mapa del disco"))
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .mb(px(space::S))
            .rounded(px(radius::PANEL))
            .overflow_hidden()
            .bg(theme.panel)
            .border_1()
            .border_color(theme.separator)
            .child(measure);
        for (index, (node, rect)) in children.iter().zip(rects).enumerate() {
            map = map.child(self.map_tile(index, node, rect, (width, height), theme, cx));
        }
        map
    }

    fn map_tile(
        &self,
        index: usize,
        node: &DiskNode,
        rect: Rect,
        (width, height): (f32, f32),
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tint = tile_tint(index, node, theme);
        let lit = self.disk_map.hovered == Some(index);
        let chosen = self.disk_map.selected.contains(&node.path);
        let opens = node.is_dir && !node.children.is_empty();
        let path = node.path.clone();
        let label = (rect.w >= LABEL_MIN.0 && rect.h >= LABEL_MIN.1).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(space::XS))
                .text_size(px(text_size::CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .child(div().min_w_0().truncate().child(node.name.clone()))
                .when(node.protected && !node.path.is_empty(), |d| {
                    d.child(kit::icon(Icon::Lock, 11.0, theme.text_secondary))
                })
        });
        let size = (rect.w >= SIZE_MIN.0 && rect.h >= SIZE_MIN.1).then(|| {
            div()
                .text_size(px(text_size::CAPTION))
                .text_color(theme.text_secondary)
                .truncate()
                .child(i18n::bytes(node.size))
        });
        div()
            .id(SharedString::from(format!("tile-{index}")))
            .role(Role::Button)
            .aria_label(SharedString::from(format!(
                "{}, {}",
                node.name,
                i18n::bytes(node.size)
            )))
            .absolute()
            .left(relative(rect.x / width))
            .top(relative(rect.y / height))
            .w(relative(rect.w / width))
            .h(relative(rect.h / height))
            .p(px(TILE_GAP))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.hover_map(index, *on, cx)))
            .when(opens, |d| {
                d.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.zoom_into(path.clone(), cx)))
            })
            .child(
                div()
                    .size_full()
                    .overflow_hidden()
                    .rounded(px(radius::CONTROL - 3.0))
                    .bg(tint.opacity(if lit { 0.42 } else { 0.22 }))
                    .border_1()
                    .border_color(if chosen {
                        theme.brand
                    } else {
                        tint.opacity(if lit { 0.8 } else { 0.4 })
                    })
                    .px(px(space::XS + 2.0))
                    .py(px(space::XS))
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .children(label)
                    .children(size),
            )
    }

    /// The biggest items of the folder on screen, to choose, show or open.
    fn biggest_list(
        &self,
        current: &DiskNode,
        children: &[&DiskNode],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut list = div()
            .id("map-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col();
        for (index, node) in children.iter().enumerate() {
            list = list.child(self.biggest_row(index, node, current.size, theme, cx));
        }
        div()
            .w(px(LIST_WIDTH))
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(theme.separator)
            .child(
                div()
                    .px(px(space::L))
                    .pt(px(space::M))
                    .pb(px(space::S))
                    .child(kit::section_label(
                        tr("Maiores aqui", "Biggest here", "Lo más grande aquí"),
                        theme,
                    )),
            )
            .child(list)
    }

    fn biggest_row(
        &self,
        index: usize,
        node: &DiskNode,
        total: u64,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selectable = DiskMap::can_select(node);
        let checked = selectable && self.disk_map.selected.contains(&node.path);
        let opens = node.is_dir && !node.children.is_empty();
        let tint = tile_tint(index, node, theme);
        let lit = self.disk_map.hovered == Some(index);
        let path = node.path.clone();
        let open_path = node.path.clone();
        let glyph = if node.is_dir || node.other_count.is_some() {
            Icon::Folder
        } else {
            Icon::File
        };
        div()
            .id(SharedString::from(format!("map-row-{index}")))
            .h(px(LIST_ROW))
            .flex_none()
            .px(px(space::L))
            .flex()
            .items_center()
            .gap(px(space::S))
            .when(lit, |d| d.bg(theme.text.opacity(0.05)))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| this.hover_map(index, *on, cx)))
            .child(
                kit::checkbox(
                    SharedString::from(format!("map-check-{index}")),
                    checked,
                    selectable,
                    node.name.clone(),
                    theme,
                )
                .when(selectable, |c| {
                    c.on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.set_map_selected(&path, !checked, cx)
                        }),
                    )
                }),
            )
            .child(kit::icon(glyph, 15.0, tint))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::XS))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(text_size::CALLOUT))
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(node.name.clone()),
                            )
                            .when(node.protected && !node.path.is_empty(), |d| {
                                d.child(kit::icon(Icon::Lock, 12.0, theme.text_secondary))
                            })
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(text_size::CAPTION))
                                    .text_color(theme.text_secondary)
                                    .child(i18n::bytes(node.size)),
                            ),
                    )
                    .child(kit::share_bar(node.size, total, tint, theme).h(px(4.0))),
            )
            .when(!node.path.is_empty(), |d| {
                d.child(self.reveal_button(&node.path, &node.name, theme, cx))
            })
            .when(opens, |d| {
                d.child(
                    kit::icon_button(
                        SharedString::from(format!("map-open-{index}")),
                        Icon::ChevronRight,
                        tr(
                            &format!("Abrir {}", node.name),
                            &format!("Open {}", node.name),
                            &format!("Abrir {}", node.name),
                        ),
                        theme,
                    )
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.zoom_into(open_path.clone(), cx)),
                    ),
                )
            })
    }
}

/// The color of a tile: one of the category colors in turn, gray for the "other" tile.
fn tile_tint(index: usize, node: &DiskNode, theme: &Theme) -> Hsla {
    const ORDER: [Category; 6] = [
        Category::System,
        Category::Developer,
        Category::Ai,
        Category::Orphans,
        Category::Browsers,
        Category::OldFiles,
    ];
    if node.other_count.is_some() {
        theme.text_tertiary
    } else {
        theme.tint(ORDER[index % ORDER.len()])
    }
}

/// "34%", or "<1%" for a sliver.
fn share_text(part: u64, whole: u64) -> String {
    if whole == 0 {
        return "0%".into();
    }
    let percent = part as f64 * 100.0 / whole as f64;
    if percent > 0.0 && percent < 1.0 {
        "<1%".into()
    } else {
        format!("{}%", percent.round() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::share_text;

    #[test]
    fn shares_round_and_show_slivers() {
        assert_eq!(share_text(1, 3), "33%");
        assert_eq!(share_text(1, 1000), "<1%");
        assert_eq!(share_text(0, 0), "0%");
    }
}
