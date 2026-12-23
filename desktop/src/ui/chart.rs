//! The donut chart of what can be freed: one arc per kind of item, in the kinds' colors,
//! then a thinner, lighter arc per scan group, so what needs a look stands apart from the
//! cleanup. Pointing at an arc lights it up and the middle of the ring says what it is.

use std::f32::consts::TAU;

use allclean_engine::Category;
use gpui::{
    Bounds, DispatchPhase, FontWeight, Hsla, IntoElement, MouseMoveEvent, PathBuilder, Pixels,
    Point, Role, SharedString, canvas, div, point, prelude::*, px,
};

use crate::app::{CATEGORIES, Root, category_title};
use crate::i18n::{self, tr};
use crate::settings::ScanGroup;
use crate::theme::{Theme, space, text_size};
use crate::ui::overview::group_tint;

/// Width of the ring.
const STROKE: f32 = 18.0;
/// Width of the arc under the pointer.
const STROKE_HOVERED: f32 = 24.0;
/// Width of a scan group's arc, thinner so it reads as "to review", not cleanup.
const STROKE_GROUP: f32 = 10.0;
/// How strong a scan group's color is, next to the cleanup kinds'.
const GROUP_OPACITY: f32 = 0.6;
/// Room around the ring that still counts as pointing at it.
const SLACK: f32 = 4.0;
/// A thin gap between arcs, as a share of the whole ring.
const GAP: f32 = 0.006;
/// Longest piece drawn as one arc, so an arc never has to choose between two ways around.
const MAX_PIECE: f32 = 0.25;

/// What one arc of the ring stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slice {
    /// A cleanup kind.
    Category(Category),
    /// A scan group, to review before anything goes.
    Group(ScanGroup),
}

impl Slice {
    fn color(self, theme: &Theme) -> Hsla {
        match self {
            Slice::Category(category) => theme.tint(category),
            Slice::Group(group) => group_tint(group, theme),
        }
    }

    fn stroke(self) -> f32 {
        match self {
            Slice::Category(_) => STROKE,
            Slice::Group(_) => STROKE_GROUP,
        }
    }
}

/// One part of the ring, from `start` to `end` as shares of a full turn from the top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub slice: Slice,
    pub start: f32,
    pub end: f32,
}

/// One arc per part that holds something, in order, with a thin gap between arcs.
pub fn arcs(parts: &[(Slice, u64)]) -> Vec<Arc> {
    let parts: Vec<_> = parts.iter().filter(|(_, size)| *size > 0).collect();
    let sum: u64 = parts.iter().map(|(_, size)| size).sum();
    if sum == 0 {
        return Vec::new();
    }
    let gap = if parts.len() > 1 { GAP } else { 0.0 };
    let mut start = 0.0;
    parts
        .into_iter()
        .map(|(slice, size)| {
            let share = *size as f32 / sum as f32;
            let arc = Arc {
                slice: *slice,
                start: start + gap / 2.0,
                end: (start + share - gap / 2.0).max(start + gap / 2.0),
            };
            start += share;
            arc
        })
        .collect()
}

/// The part whose arc is under `position`, for a ring of `diameter` drawn in `bounds`.
pub fn hit_test(
    arcs: &[Arc],
    bounds: Bounds<Pixels>,
    diameter: f32,
    position: Point<Pixels>,
) -> Option<Slice> {
    let center = bounds.center();
    let dx = f32::from(position.x - center.x);
    let dy = f32::from(position.y - center.y);
    let distance = dx.hypot(dy);
    let radius = (diameter - STROKE) / 2.0;
    let reach = STROKE_HOVERED / 2.0 + SLACK;
    if (distance - radius).abs() > reach {
        return None;
    }
    // Clockwise from the top, as a share of a full turn.
    let turn = dx.atan2(-dy).rem_euclid(TAU) / TAU;
    arcs.iter()
        .find(|arc| turn >= arc.start - GAP && turn <= arc.end + GAP)
        .map(|arc| arc.slice)
}

/// A point on a circle, `turn` of the way round clockwise from the top.
fn on_circle(center: Point<Pixels>, radius: f32, turn: f32) -> Point<Pixels> {
    let angle = turn * TAU;
    point(
        center.x + px(radius * angle.sin()),
        center.y - px(radius * angle.cos()),
    )
}

/// Strokes the part of a circle from `start` to `end` (shares of a turn), in short pieces.
fn stroke_arc(
    window: &mut gpui::Window,
    center: Point<Pixels>,
    radius: f32,
    (start, end): (f32, f32),
    width: f32,
    color: Hsla,
) {
    if end - start <= 0.0 {
        return;
    }
    let pieces = ((end - start) / MAX_PIECE).ceil().max(1.0) as usize;
    let step = (end - start) / pieces as f32;
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(on_circle(center, radius, start));
    for piece in 1..=pieces {
        path.arc_to(
            point(px(radius), px(radius)),
            px(0.0),
            false,
            true,
            on_circle(center, radius, start + step * piece as f32),
        );
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl Root {
    /// The ring of `diameter` pixels with what it shows written in its middle.
    pub(super) fn donut(
        &self,
        diameter: f32,
        theme: &Theme,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        let freeable = self.freeable();
        let parts: Vec<(Slice, u64)> = CATEGORIES
            .iter()
            .map(|c| (Slice::Category(*c), self.total_in(*c)))
            .chain(
                ScanGroup::SHOWN
                    .iter()
                    .map(|g| (Slice::Group(*g), freeable.share(*g))),
            )
            .collect();
        let arcs = arcs(&parts);
        let hovered = self.chart_hover.map(|h| h.slice);
        let colors: Vec<Hsla> = arcs
            .iter()
            .map(|a| match a.slice {
                Slice::Category(_) => a.slice.color(theme),
                Slice::Group(_) => a.slice.color(theme).opacity(GROUP_OPACITY),
            })
            .collect();
        let track = theme.text.opacity(0.07);
        let root = cx.entity().downgrade();

        let ring = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let center = bounds.center();
                let radius = (diameter - STROKE) / 2.0;
                stroke_arc(window, center, radius, (0.0, 1.0), STROKE, track);
                for (arc, color) in arcs.iter().zip(&colors) {
                    let stroke = arc.slice.stroke();
                    let (width, color) = match hovered {
                        Some(h) if h == arc.slice => (stroke + STROKE_HOVERED - STROKE, *color),
                        Some(_) => (stroke, color.opacity(0.4)),
                        None => (stroke, *color),
                    };
                    stroke_arc(window, center, radius, (arc.start, arc.end), width, color);
                }
                let arcs = arcs.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let under = hitbox
                        .is_hovered_at(event.position, window)
                        .then(|| hit_test(&arcs, bounds, diameter, event.position))
                        .flatten();
                    root.update(cx, |root, cx| root.hover_chart(under, cx)).ok();
                });
            },
        )
        .absolute()
        .inset_0();

        let count = self.cleanup_item_count();
        let (big, small, caption) = match hovered {
            Some(Slice::Category(category)) => {
                let items = self.items_in(category).count();
                (
                    i18n::bytes(self.total_in(category)),
                    category_title(category),
                    i18n::count(
                        items,
                        ("item", "itens"),
                        ("item", "items"),
                        ("elemento", "elementos"),
                    ),
                )
            }
            Some(Slice::Group(group)) => (
                i18n::bytes(freeable.share(group)),
                group.title(),
                tr("para revisar", "to review", "para revisar"),
            ),
            None => (
                count.to_string(),
                String::new(),
                tr(
                    if count == 1 { "item" } else { "itens" },
                    if count == 1 { "item" } else { "items" },
                    if count == 1 { "elemento" } else { "elementos" },
                ),
            ),
        };
        let label = match hovered {
            Some(_) => format!("{small}: {big}, {caption}"),
            None => found_label(count),
        };
        let middle = div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(2.0))
            .px(px(STROKE_HOVERED + space::S))
            .when(!small.is_empty(), |d| {
                d.child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(px(text_size::CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hovered.map_or(theme.text, |s| s.color(theme)))
                        .child(small),
                )
            })
            .child(
                div()
                    .text_size(px(if hovered.is_some() {
                        text_size::HEADING + 2.0
                    } else {
                        30.0
                    }))
                    .font_weight(FontWeight::SEMIBOLD)
                    .whitespace_nowrap()
                    .child(big),
            )
            .child(
                div()
                    .text_size(px(text_size::CAPTION))
                    .text_color(theme.text_secondary)
                    .child(caption),
            );

        div()
            .id("chart")
            .role(Role::Image)
            .aria_label(SharedString::from(label))
            .relative()
            .flex_none()
            .size(px(diameter))
            .child(ring)
            .child(middle)
    }
}

/// The line in the middle of the ring: "1 item encontrado" / "3 itens encontrados".
fn found_label(count: usize) -> String {
    if count == 1 {
        tr("1 item encontrado", "1 item found", "1 elemento encontrado")
    } else {
        tr(
            &format!("{count} itens encontrados"),
            &format!("{count} items found"),
            &format!("{count} elementos encontrados"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn one_item_found_is_singular() {
        let label = found_label(1);
        for plural in ["1 itens", "1 items", "1 elementos"] {
            assert!(!label.contains(plural), "{label}");
        }
        assert!(found_label(2).starts_with('2'));
    }

    fn ring() -> Bounds<Pixels> {
        Bounds::new(point(px(0.0), px(0.0)), size(px(168.0), px(168.0)))
    }

    #[test]
    fn arcs_share_the_ring_by_size() {
        let arcs = arcs(&[
            (Slice::Category(Category::System), 300),
            (Slice::Category(Category::Browsers), 0),
            (Slice::Group(ScanGroup::LargeFiles), 100),
        ]);
        assert_eq!(arcs.len(), 2);
        assert_eq!(arcs[0].slice, Slice::Category(Category::System));
        assert_eq!(arcs[1].slice, Slice::Group(ScanGroup::LargeFiles));
        assert!((arcs[0].start - GAP / 2.0).abs() < 1e-6);
        assert!((arcs[0].end - (0.75 - GAP / 2.0)).abs() < 1e-6);
        assert!((arcs[1].end - (1.0 - GAP / 2.0)).abs() < 1e-6);
    }

    #[test]
    fn nothing_found_draws_no_arc() {
        assert!(arcs(&[(Slice::Category(Category::System), 0)]).is_empty());
    }

    #[test]
    fn pointing_finds_the_arc_under_the_pointer() {
        let system = Slice::Category(Category::System);
        let duplicates = Slice::Group(ScanGroup::Duplicates);
        let arcs = arcs(&[(system, 1), (duplicates, 1)]);
        let radius = (168.0 - STROKE) / 2.0;
        // Right of the center is a quarter turn: the first half of the ring.
        let right = point(px(84.0 + radius), px(84.0));
        assert_eq!(hit_test(&arcs, ring(), 168.0, right), Some(system));
        let left = point(px(84.0 - radius), px(84.0));
        assert_eq!(hit_test(&arcs, ring(), 168.0, left), Some(duplicates));
        // The middle of the ring is not on any arc.
        let middle = point(px(84.0), px(84.0));
        assert_eq!(hit_test(&arcs, ring(), 168.0, middle), None);
    }
}
