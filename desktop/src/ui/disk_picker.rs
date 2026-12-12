//! The row of disks a tool can look in: the home folder first, then every other mounted
//! disk. Each one shows its name and how full it is.

use gpui::{
    Context, ElementId, FontWeight, IntoElement, Role, SharedString, Toggled, div, prelude::*, px,
    relative,
};

use crate::app::Root;
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::tools::places::{Place, other_disks};
use crate::ui::icons::Icon;
use crate::ui::kit;

/// Width of one disk in the row.
const TILE_WIDTH: f32 = 236.0;

/// One choice in the picker, as drawn.
struct Choice {
    place: Place,
    glyph: Icon,
    name: String,
    space: Option<(u64, u64)>,
}

impl Root {
    /// The picker for one tool. `on_pick` gets the place chosen, only when it changes.
    pub(super) fn disk_picker(
        &self,
        id: &'static str,
        chosen: &Place,
        enabled: bool,
        on_pick: impl Fn(&mut Root, Place, &mut Context<Root>) + Clone + 'static,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut row = div()
            .id(id)
            .role(Role::RadioGroup)
            .aria_label(tr("Onde procurar", "Where to look", "Dónde buscar"))
            .flex()
            .flex_wrap()
            .gap(px(space::S));
        for (index, choice) in self.disk_choices().into_iter().enumerate() {
            let selected = &choice.place == chosen;
            let place = choice.place.clone();
            let on_pick = on_pick.clone();
            row = row.child(
                disk_tile(
                    SharedString::from(format!("{id}-{index}")),
                    &choice,
                    selected,
                    enabled,
                    theme,
                )
                .when(enabled && !selected, |tile| {
                    tile.on_click(cx.listener(move |this, _, _, cx| {
                        on_pick(this, place.clone(), cx);
                        cx.notify();
                    }))
                }),
            );
        }
        row
    }

    fn disk_choices(&self) -> Vec<Choice> {
        let home = Choice {
            place: None,
            glyph: Icon::Home,
            name: tr(
                "Sua pasta pessoal",
                "Your home folder",
                "Tu carpeta personal",
            ),
            space: self.disk,
        };
        let others = other_disks(&self.volumes).map(|v| Choice {
            place: Some(v.path.clone()),
            glyph: Icon::HardDrive,
            name: v.name.clone(),
            space: Some((v.free_bytes, v.total_bytes)),
        });
        std::iter::once(home).chain(others).collect()
    }
}

fn disk_tile(
    id: impl Into<ElementId>,
    choice: &Choice,
    selected: bool,
    enabled: bool,
    theme: &Theme,
) -> gpui::Stateful<gpui::Div> {
    let hover = theme.fill;
    let space_line = choice.space.map(|(free, total)| {
        tr(
            &format!("{} livres de {}", i18n::bytes(free), i18n::bytes(total)),
            &format!("{} free of {}", i18n::bytes(free), i18n::bytes(total)),
            &format!("{} libres de {}", i18n::bytes(free), i18n::bytes(total)),
        )
    });
    let used = choice
        .space
        .map(|(free, total)| total.saturating_sub(free) as f32 / total.max(1) as f32);
    let tint = if used.is_some_and(|u| u > 0.9) {
        theme.warning
    } else {
        theme.brand
    };
    div()
        .id(id)
        .focusable()
        .tab_stop(enabled)
        .role(Role::RadioButton)
        .aria_label(SharedString::from(choice.name.clone()))
        .aria_toggled(if selected {
            Toggled::True
        } else {
            Toggled::False
        })
        .w(px(TILE_WIDTH))
        .px(px(space::M))
        .py(px(space::S))
        .flex()
        .items_center()
        .gap(px(space::S + 2.0))
        .rounded(px(radius::CONTROL))
        .border_1()
        .when(selected, |d| {
            d.border_color(theme.brand).bg(theme.brand.opacity(0.08))
        })
        .when(!selected, |d| {
            d.border_color(theme.separator)
                .bg(theme.panel)
                .when(enabled, |d| d.cursor_pointer().hover(move |s| s.bg(hover)))
        })
        .when(!enabled && !selected, |d| d.opacity(0.5))
        .focus_visible(|s| s.border_color(theme.brand))
        .child(kit::icon(
            choice.glyph,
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
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(text_size::CALLOUT))
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(choice.name.clone()),
                )
                .when_some(space_line, |d, line| {
                    d.child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(line),
                    )
                })
                .when_some(used, |d, used| {
                    d.child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(theme.text.opacity(0.08))
                            .child(div().h_full().rounded_full().bg(tint).w(relative(used))),
                    )
                }),
        )
}
