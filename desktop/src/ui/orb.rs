//! The round brush at the heart of the overview, like the Mac's scan orb. At rest it glows
//! softly. While a scan or a clean runs, the brush sweeps back and forth and kicks up a little
//! dust, a bright arc circles it, the glow breathes and the six kinds of things AllClean looks
//! at circle around it, each one lighting up as the arc passes.
//!
//! Every moving part comes from one repeating animation, so GPUI's reduced motion setting
//! shows the orb at rest.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, BoxShadow, Div, ElementId, Hsla, IntoElement, Role,
    SharedString, Transformation, div, linear_color_stop, linear_gradient, point, prelude::*, px,
    radians, svg,
};

use crate::app::{CATEGORIES, category_icon};
use crate::theme::Theme;
use crate::ui::kit::{self, BrushPart};

/// One loop of the whole animation. Each part below repeats a whole number of times in it.
const LOOP_SECONDS: f32 = 24.0;
/// One sweep of the brush, left and back.
const SWEEP_SECONDS: f32 = 1.2;
/// One turn of the bright arc.
const ARC_SECONDS: f32 = 1.6;
/// One breath of the glow.
const BREATH_SECONDS: f32 = 2.4;
/// How far the brush tilts each way, in degrees.
const SWEEP_DEGREES: f32 = 13.0;
/// Where a hand would hold the brush, as a share of the brush's box.
const GRIP: (f32, f32) = (0.78, 0.15);
/// How long the arc's bright tail is, in degrees, as drawn in `brand/scan-arc.svg`.
const ARC_DEGREES: f32 = 108.0;
/// The specks of dust the bristles kick up.
const SPECKS: usize = 4;

/// The colors the orb needs, copied out of the theme so the animation can keep them.
#[derive(Clone, Copy)]
struct Palette {
    brand: Hsla,
    icon_start: Hsla,
    icon_end: Hsla,
    brush_handle: Hsla,
    brush_bristles: Hsla,
    tints: [Hsla; CATEGORIES.len()],
}

impl Palette {
    fn new(theme: &Theme) -> Palette {
        Palette {
            brand: theme.brand,
            icon_start: theme.icon_start,
            icon_end: theme.icon_end,
            brush_handle: theme.brush_handle,
            brush_bristles: theme.brush_bristles,
            tints: CATEGORIES.map(|c| theme.tint(c)),
        }
    }
}

/// The orb with a disc of `size` pixels. `busy` is true while a scan or a clean runs.
pub fn orb(
    id: impl Into<ElementId>,
    size: f32,
    busy: bool,
    label: impl Into<SharedString>,
    theme: &Theme,
    reduce_motion: bool,
) -> AnyElement {
    let palette = Palette::new(theme);
    let frame = frame_side(size, busy);
    let id = id.into();
    let shell = div()
        .id(id.clone())
        .role(Role::Image)
        .aria_label(label.into())
        .relative()
        .flex_none()
        .size(px(frame));
    if !busy {
        return shell
            .child(layers(size, frame, None, palette))
            .into_any_element();
    }
    let dust = !reduce_motion;
    shell
        .child(div().size_full().with_animation(
            id,
            Animation::new(Duration::from_secs_f32(LOOP_SECONDS)).repeat(),
            move |layer, delta| {
                let moment = Moment::at(delta * LOOP_SECONDS, dust);
                layer.child(layers(size, frame, Some(moment), palette))
            },
        ))
        .into_any_element()
}

/// The side of the square the orb takes for a disc of `size`. Busy, the icons circle
/// around the disc and need the room; at rest the glow alone does.
pub fn frame_side(size: f32, busy: bool) -> f32 {
    size * if busy { 2.1 } else { 1.7 }
}

/// A small brush that sweeps on its own, for places too small for the orb.
pub fn sweeping_brush(id: impl Into<ElementId>, size: f32, theme: &Theme) -> impl IntoElement {
    let (handle, bristles) = (theme.brand, theme.brand_light);
    div().size(px(size)).flex_none().with_animation(
        id,
        Animation::new(Duration::from_secs_f32(SWEEP_SECONDS)).repeat(),
        move |layer, delta| layer.child(brush(size, sweep_angle(delta), handle, bristles)),
    )
}

/// Where every moving part is at one point of the loop.
#[derive(Clone, Copy)]
struct Moment {
    /// Tilt of the brush, in radians.
    tilt: f32,
    /// Where the arc's start is, in degrees clockwise from the top.
    arc: f32,
    /// How far the ring of icons has turned, in degrees.
    drift: f32,
    /// 0 to 1 and back, for the glow.
    breath: f32,
    /// Where the sweep is, 0 to 1, for the dust; `None` hides the dust.
    dust: Option<f32>,
}

impl Moment {
    fn at(seconds: f32, dust: bool) -> Moment {
        let sweep = (seconds / SWEEP_SECONDS).fract();
        Moment {
            tilt: sweep_angle(sweep),
            arc: (seconds / ARC_SECONDS).fract() * 360.0,
            drift: seconds / LOOP_SECONDS * 360.0,
            breath: ((seconds / BREATH_SECONDS).fract() * TAU).sin() * 0.5 + 0.5,
            dust: dust.then_some(sweep),
        }
    }
}

/// The brush's tilt at `phase` (0 to 1) of one sweep: still at 0, left, then right, then still.
fn sweep_angle(phase: f32) -> f32 {
    SWEEP_DEGREES.to_radians() * (phase * TAU).sin()
}

/// Everything in the orb, back to front. `moment` is `None` at rest.
fn layers(size: f32, frame: f32, moment: Option<Moment>, palette: Palette) -> Div {
    let breath = moment.map_or(0.4, |m| m.breath);
    let mut stack = div().absolute().inset_0();
    if let Some(moment) = moment {
        stack = stack.children(orbit(size, frame, moment, palette));
    }
    stack
        .child(ring(size, frame, moment.map(|m| m.arc), palette))
        .child(disc(size, frame, breath, moment, palette))
}

/// Places a square box of `side` with its center at the center of the frame, moved by `offset`.
fn centered(side: f32, frame: f32, offset: (f32, f32)) -> Div {
    div()
        .absolute()
        .left(px((frame - side) / 2.0 + offset.0))
        .top(px((frame - side) / 2.0 + offset.1))
        .size(px(side))
}

/// The pale track around the disc and, while busy, the bright arc running along it.
fn ring(size: f32, frame: f32, arc: Option<f32>, palette: Palette) -> Div {
    const WIDTH: f32 = 5.0;
    // The track's border is drawn inside its box, so its middle sits on the arc's path.
    let path_diameter = size + 30.0;
    let track = centered(path_diameter + WIDTH, frame, (0.0, 0.0))
        .rounded_full()
        .border_5()
        .border_color(palette.brand.opacity(0.14));
    let mut ring = div().absolute().inset_0().child(track);
    if let Some(start) = arc {
        // In scan-arc.svg the path's radius is 47 of 100.
        let side = path_diameter / 0.94;
        ring = ring.child(
            centered(side, frame, (0.0, 0.0)).child(
                svg()
                    .path("brand/scan-arc.svg")
                    .size(px(side))
                    .text_color(palette.brand)
                    .with_transformation(Transformation::rotate(radians(start.to_radians()))),
            ),
        );
    }
    ring
}

/// The blue disc with the brush on it.
fn disc(size: f32, frame: f32, breath: f32, moment: Option<Moment>, palette: Palette) -> Div {
    let glow = BoxShadow::new(
        px(0.0),
        px(0.0),
        palette.brand.opacity(0.30 + 0.12 * breath),
    )
    .blur_radius(px(size * 0.45))
    .spread_radius(px(size * (0.06 + 0.06 * breath)));
    let drop =
        BoxShadow::new(px(0.0), px(12.0), palette.icon_end.opacity(0.35)).blur_radius(px(22.0));
    let brush_side = size * 0.56;
    let inset = (size - brush_side) / 2.0;
    let tilt = moment.map_or(0.0, |m| m.tilt);
    centered(size, frame, (0.0, 0.0))
        .rounded_full()
        .bg(linear_gradient(
            135.0,
            linear_color_stop(palette.icon_start, 0.0),
            linear_color_stop(palette.icon_end, 1.0),
        ))
        .shadow(vec![glow, drop])
        .child(
            // A soft highlight on the upper half, like light falling on the app icon.
            div()
                .absolute()
                .inset(px(3.0))
                .rounded_full()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(gpui::white().opacity(0.22), 0.0),
                    linear_color_stop(gpui::white().opacity(0.0), 0.5),
                )),
        )
        .children(
            moment
                .and_then(|m| m.dust)
                .map(|sweep| dust(size, inset, brush_side, sweep, palette)),
        )
        .child(div().absolute().left(px(inset)).top(px(inset)).child(brush(
            brush_side,
            tilt,
            palette.brush_handle,
            palette.brush_bristles,
        )))
}

/// The brush in a box of `side`, tilted by `tilt` radians around where a hand holds it.
fn brush(side: f32, tilt: f32, handle: Hsla, bristles: Hsla) -> Div {
    // GPUI turns an SVG around its center; moving it afterwards turns it around the grip.
    let (cx, cy) = (side / 2.0, side / 2.0);
    let (gx, gy) = (GRIP.0 * side, GRIP.1 * side);
    let (dx, dy) = (cx - gx, cy - gy);
    let (sin, cos) = tilt.sin_cos();
    let shift = point(px(cos * dx - sin * dy - dx), px(sin * dx + cos * dy - dy));
    let turn = Transformation::rotate(radians(tilt)).with_translation(shift);
    div()
        .relative()
        .size(px(side))
        .flex_none()
        .child(kit::brush_part(BrushPart::Handle, side, handle).with_transformation(turn))
        .child(kit::brush_part(BrushPart::Bristles, side, bristles).with_transformation(turn))
}

/// Specks of dust that leave the bristles and fade, one after the other.
fn dust(size: f32, inset: f32, brush_side: f32, sweep: f32, palette: Palette) -> Div {
    let mut specks = div().absolute().inset_0();
    for index in 0..SPECKS {
        let life = (sweep + index as f32 / SPECKS as f32).fract();
        // Alternate sides, so the dust follows the brush both ways.
        let side = if index % 2 == 0 { -1.0 } else { 1.0 };
        // The bristles' tips run along the bottom left of the brush's box.
        let start_x = inset + brush_side * (0.18 + 0.12 * index as f32);
        let start_y = inset + brush_side * (0.88 - 0.05 * index as f32);
        let x = start_x + side * life * size * 0.16;
        let y = start_y - life * size * 0.12;
        let diameter = size * 0.05 * (1.0 - 0.4 * life);
        let alpha = (life * PI).sin() * 0.95;
        specks = specks.child(
            div()
                .absolute()
                .left(px(x - diameter / 2.0))
                .top(px(y - diameter / 2.0))
                .size(px(diameter))
                .rounded_full()
                .bg(palette.brush_handle.opacity(alpha)),
        );
    }
    specks
}

/// The six kinds of things AllClean looks at, on a slowly turning circle around the orb.
/// The arc's position decides which one is lit.
fn orbit(size: f32, frame: f32, moment: Moment, palette: Palette) -> Vec<Div> {
    const TILE: f32 = 30.0;
    let radius = size * 0.5 + 58.0;
    CATEGORIES
        .iter()
        .enumerate()
        .map(|(index, category)| {
            let angle = index as f32 / CATEGORIES.len() as f32 * 360.0 + moment.drift;
            // How far the bright end of the arc has gone past this icon: it lights up as
            // the end reaches it and fades over the next 80 degrees.
            let past = (moment.arc + ARC_DEGREES - angle).rem_euclid(360.0);
            let lit = if past < 80.0 { 1.0 - past / 80.0 } else { 0.0 };
            let tint = palette.tints[index];
            let side = TILE * (1.0 + 0.18 * lit);
            let (sin, cos) = (angle - 90.0).to_radians().sin_cos();
            centered(side, frame, (radius * cos, radius * sin))
                .rounded_full()
                .bg(tint.opacity(0.14 + 0.86 * lit))
                .flex()
                .items_center()
                .justify_center()
                .child(kit::icon(
                    category_icon(*category),
                    13.0 * (1.0 + 0.18 * lit),
                    if lit > 0.05 { gpui::white() } else { tint },
                ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_repeats_within_one_loop() {
        for part in [SWEEP_SECONDS, ARC_SECONDS, BREATH_SECONDS] {
            let turns = LOOP_SECONDS / part;
            assert!((turns - turns.round()).abs() < 1e-4, "{part}");
        }
    }

    #[test]
    fn the_brush_starts_and_ends_upright() {
        assert_eq!(sweep_angle(0.0), 0.0);
        assert!(sweep_angle(1.0).abs() < 1e-5);
        assert!(sweep_angle(0.25) > 0.0 && sweep_angle(0.75) < 0.0);
    }
}
