//! Small building blocks shared by every page. Colors and sizes come from the theme.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, Div, ElementId, FontWeight, Hsla, IntoElement, Role, SharedString,
    Stateful, Styled, Svg, Toggled, Transformation, div, percentage, prelude::*, px, relative, svg,
};

use crate::theme::{Theme, radius, space, text_size};
use crate::ui::icons::Icon;

/// Height of buttons and fields.
pub const CONTROL_HEIGHT: f32 = space::XL + space::S;

pub fn icon(icon: Icon, size: f32, color: Hsla) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}

/// The app icon drawn from the same brush as the Mac app.
pub fn brand_tile(size: f32) -> impl IntoElement {
    gpui::img("brand/tile.svg").size(px(size)).flex_none()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Secondary,
    Danger,
}

/// A focusable control with a visible keyboard focus ring.
fn control(id: impl Into<ElementId>, theme: &Theme, ring: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .focusable()
        .tab_stop(true)
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(move |s| s.border_color(ring))
        .text_size(px(text_size::BODY))
        .text_color(theme.text)
}

pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    kind: Kind,
    enabled: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    button_shell(id, label.clone(), kind, enabled, theme).child(label)
}

fn button_shell(
    id: impl Into<ElementId>,
    label: SharedString,
    kind: Kind,
    enabled: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let (bg, fg, border, ring) = match kind {
        Kind::Primary => (theme.button, theme.on_brand, theme.button, theme.text),
        Kind::Danger => (
            theme.danger_button,
            theme.on_brand,
            theme.danger_button,
            theme.text,
        ),
        Kind::Secondary => (theme.panel, theme.text, theme.separator, theme.brand),
    };
    let hover = if kind == Kind::Secondary {
        theme.fill
    } else {
        bg.opacity(0.88)
    };
    control(id, theme, ring)
        .role(Role::Button)
        .aria_label(label.clone())
        .h(px(CONTROL_HEIGHT))
        .px(px(space::M))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(space::S))
        .rounded(px(radius::CONTROL))
        .bg(bg)
        .border_color(border)
        .text_color(fg)
        .font_weight(FontWeight::MEDIUM)
        .whitespace_nowrap()
        .when(enabled, |b| b.cursor_pointer().hover(move |s| s.bg(hover)))
        .when(!enabled, |b| b.opacity(0.45).tab_stop(false))
}

pub fn button_with_icon(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: impl Into<SharedString>,
    kind: Kind,
    enabled: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let color = if kind == Kind::Secondary {
        theme.text
    } else {
        theme.on_brand
    };
    let label: SharedString = label.into();
    button_shell(id, label.clone(), kind, enabled, theme)
        .child(icon(glyph, 15.0, color))
        .child(label)
}

/// A square button with only an icon; `label` is read by screen readers and shown as a tooltip text.
pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: Icon,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let size = space::XL + space::XS;
    let fill = theme.fill;
    control(id, theme, theme.brand)
        .role(Role::Button)
        .aria_label(label.into())
        .size(px(size))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(px(radius::CONTROL))
        .cursor_pointer()
        .hover(move |s| s.bg(fill))
        .child(icon(glyph, 16.0, theme.text_secondary))
}

pub fn checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    enabled: bool,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let size = space::L + 2.0;
    let mark = div()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(space::XS + 1.0))
        .when(checked, |d| d.bg(theme.brand))
        .when(!checked, |d| {
            d.bg(theme.panel)
                .border_1()
                .border_color(theme.text_tertiary)
        })
        .when(checked, |d| {
            d.child(icon(Icon::Check, 13.0, theme.on_brand))
        });
    control(id, theme, theme.brand)
        .role(Role::CheckBox)
        .aria_label(label.into())
        .aria_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        })
        .p(px(2.0))
        .rounded(px(space::XS + 3.0))
        .flex_none()
        .when(enabled, |d| d.cursor_pointer())
        .when(!enabled, |d| d.opacity(0.35).tab_stop(false))
        .child(mark)
}

pub fn switch(
    id: impl Into<ElementId>,
    on: bool,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let (w, h, knob) = (34.0, 20.0, 16.0);
    let track = div()
        .w(px(w))
        .h(px(h))
        .rounded_full()
        .bg(if on { theme.brand } else { theme.fill })
        .border_1()
        .border_color(if on { theme.brand } else { theme.separator })
        .flex()
        .items_center()
        .px(px(1.0))
        .when(on, |d| d.justify_end())
        .child(div().size(px(knob)).rounded_full().bg(if on {
            theme.on_brand
        } else {
            theme.text_tertiary
        }));
    control(id, theme, theme.brand)
        .role(Role::Switch)
        .aria_label(label.into())
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .rounded_full()
        .flex_none()
        .cursor_pointer()
        .child(track)
}

/// Segmented choice. Wrap several in `segments`.
pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    segment_shell(id, label.clone(), selected, theme).child(label)
}

/// A segmented choice with a small icon before its label.
pub fn segment_with_icon(
    id: impl Into<ElementId>,
    glyph: Icon,
    tint: Hsla,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    segment_shell(id, label.clone(), selected, theme)
        .gap(px(space::XS + 2.0))
        .child(icon(glyph, 13.0, tint))
        .child(label)
}

fn segment_shell(
    id: impl Into<ElementId>,
    label: SharedString,
    selected: bool,
    theme: &Theme,
) -> Stateful<Div> {
    let hover = theme.panel.opacity(0.6);
    control(id, theme, theme.brand)
        .role(Role::RadioButton)
        .aria_label(label.clone())
        .aria_toggled(if selected {
            Toggled::True
        } else {
            Toggled::False
        })
        .h(px(CONTROL_HEIGHT - space::S))
        .px(px(space::M))
        .flex()
        .items_center()
        .rounded(px(radius::CONTROL - 2.0))
        .text_size(px(text_size::CALLOUT))
        .whitespace_nowrap()
        .cursor_pointer()
        .when(selected, |d| {
            d.bg(theme.panel)
                .text_color(theme.text)
                .font_weight(FontWeight::MEDIUM)
        })
        .when(!selected, |d| {
            d.text_color(theme.text_secondary)
                .hover(move |s| s.bg(hover))
        })
}

pub fn segments(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::RadioGroup)
        .aria_label(label.into())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
        .p(px(3.0))
        .rounded(px(radius::CONTROL))
        .bg(theme.fill)
}

/// A quiet surface for grouped content.
pub fn panel(theme: &Theme) -> Div {
    div()
        .bg(theme.panel)
        .border_1()
        .border_color(theme.separator)
        .rounded(px(radius::PANEL))
}

/// The one brand surface on a page: pale blue, for the main summary.
pub fn brand_panel(theme: &Theme) -> Div {
    div()
        .bg(theme.brand_ice)
        .border_1()
        .border_color(theme.brand_light.opacity(0.6))
        .rounded(px(radius::FLOATING))
}

/// Something that floats over content: the action bar and the toast.
pub fn floating(theme: &Theme) -> Div {
    div()
        .bg(theme.panel)
        .border_1()
        .border_color(theme.separator)
        .rounded(px(radius::FLOATING))
        .shadow_sm()
}

/// A thin bar whose length is a share of `scale`; the same scale across a list.
pub fn share_bar(value: u64, scale: u64, tint: Hsla, theme: &Theme) -> Div {
    let fraction = if scale > 0 {
        (value as f32 / scale as f32).min(1.0)
    } else {
        0.0
    };
    div()
        .w_full()
        .h(px(6.0))
        .rounded_full()
        .bg(theme.text.opacity(0.08))
        .child(
            div()
                .h_full()
                .rounded_full()
                .bg(tint)
                .when(value > 0, |d| d.w(relative(fraction)).min_w(px(4.0)))
                .when(value == 0, |d| d.w(px(0.0))),
        )
}

pub fn spinner(id: impl Into<ElementId>, theme: &Theme) -> impl IntoElement {
    icon(Icon::Loader, 16.0, theme.text_secondary).with_animation(
        id,
        Animation::new(Duration::from_millis(900)).repeat(),
        |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
    )
}

pub fn divider(theme: &Theme) -> Div {
    div().h(px(1.0)).w_full().bg(theme.separator)
}

/// A small rounded square with an icon in a soft wash of its color.
pub fn icon_tile(glyph: Icon, tint: Hsla, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(radius::CONTROL))
        .bg(tint.opacity(0.14))
        .child(icon(glyph, (size * 0.48).round(), tint))
}

/// The top of a page: an icon tile, the title and one line under it.
/// Pages add their controls below it with `.child`.
pub fn page_header(
    glyph: Icon,
    tint: Hsla,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    let title: SharedString = title.into();
    div().w_full().flex().flex_col().gap(px(space::L)).child(
        div()
            .flex()
            .items_center()
            .gap(px(space::M))
            .child(icon_tile(glyph, tint, 40.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .id("page-title")
                            .role(Role::Heading)
                            .aria_label(title.clone())
                            .text_size(px(text_size::HEADING + 2.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::CALLOUT))
                            .text_color(theme.text_secondary)
                            .child(detail.into()),
                    ),
            ),
    )
}

/// The row of controls under a page header: search, filters and actions.
pub fn controls_row() -> Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(space::M))
}

pub fn section_label(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(text_size::SECTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(text.into())
}

pub fn footnote(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .text_size(px(text_size::CAPTION))
        .text_color(theme.text_secondary)
        .child(text.into())
}

/// A centered message for loading, empty and error states.
pub fn state_message(theme: &Theme) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(space::S))
        .p(px(space::XL))
        // Sits a little above the middle, where the eye expects it.
        .pb(px(space::XXL * 2.0))
        .text_color(theme.text_secondary)
}

/// The title line of a state message.
pub fn state_title(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .pt(px(space::S))
        .max_w(px(480.0))
        .text_center()
        .text_size(px(text_size::SECTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text)
        .child(text.into())
}

/// The quieter line under a state message's title.
pub fn state_detail(text: impl Into<SharedString>) -> Div {
    div()
        .max_w(px(420.0))
        .text_center()
        .text_size(px(text_size::CALLOUT))
        .child(text.into())
}

/// Room above a state message's button, so it reads as the next step.
pub fn state_action(button: impl IntoElement) -> Div {
    div().pt(px(space::M)).child(button)
}

/// Side of the round picture above a state message.
const STATE_ART: f32 = 76.0;

/// The round picture above a state message: a soft disc of `tint` with `content` in it.
fn state_art(tint: Hsla, content: impl IntoElement) -> Div {
    div()
        .size(px(STATE_ART))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(tint.opacity(0.10))
        .border_1()
        .border_color(tint.opacity(0.18))
        .child(content)
}

/// The brand's brush in a soft disc: for lists that are empty because all is clean.
pub fn state_brush(theme: &Theme) -> Div {
    state_art(
        theme.brand,
        brush(STATE_ART * 0.5, theme.brand, theme.brand_light),
    )
}

/// An icon in a soft disc of its color, for the other empty states.
pub fn state_icon(glyph: Icon, tint: Hsla) -> Div {
    state_art(tint, icon(glyph, (STATE_ART * 0.4).round(), tint))
}

/// The brush, drawn in its two shades. Both parts share one square box.
pub fn brush(size: f32, handle: Hsla, bristles: Hsla) -> Div {
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(brush_part(BrushPart::Handle, size, handle))
        .child(brush_part(BrushPart::Bristles, size, bristles))
}

#[derive(Clone, Copy)]
pub enum BrushPart {
    Handle,
    Bristles,
}

impl BrushPart {
    pub fn path(self) -> &'static str {
        match self {
            BrushPart::Handle => "brand/brush-handle.svg",
            BrushPart::Bristles => "brand/brush-bristles.svg",
        }
    }
}

/// One part of the brush, placed at the top left of a box of `size`.
pub fn brush_part(part: BrushPart, size: f32, color: Hsla) -> Svg {
    svg()
        .path(part.path())
        .absolute()
        .top_0()
        .left_0()
        .size(px(size))
        .text_color(color)
}

/// A group of controls with its name above it, so each group says what it changes.
pub fn labeled(label: impl Into<SharedString>, control: impl IntoElement, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(space::XS))
        .child(
            div()
                .text_size(px(text_size::CAPTION))
                .text_color(theme.text_secondary)
                .child(label.into()),
        )
        .child(control)
}

/// The latest line from a running search, in the fixed-width font and cut in the middle.
pub fn progress_line(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .max_w(px(480.0))
        .font_family(theme.mono.clone())
        .text_size(px(text_size::CALLOUT))
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis_middle()
        .child(text.into())
}

/// A row's name on top and its path under it, both cut in the middle when too long.
pub fn name_and_path(
    name: impl Into<SharedString>,
    path: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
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
                .child(name.into()),
        )
        .child(
            div()
                .font_family(theme.mono.clone())
                .text_size(px(text_size::CAPTION))
                .text_color(theme.text_secondary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis_middle()
                .child(path.into()),
        )
}

/// The lock on a row that is in Never delete, or that AllClean won't move.
pub fn lock_badge(key: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(SharedString::from(format!("lock:{key}")))
        .role(Role::Image)
        .aria_label(crate::i18n::tr("Protegido", "Protected", "Protegido"))
        .flex_none()
        .child(icon(Icon::Lock, 14.0, theme.text_secondary))
}

/// A small word in a soft pill of its color, like "manter" or "com mudanças".
pub fn tag(text: impl Into<SharedString>, tint: Hsla) -> Div {
    div()
        .flex_none()
        .px(px(space::S - 1.0))
        .py(px(1.0))
        .rounded_full()
        .bg(tint.opacity(0.12))
        .text_size(px(text_size::CAPTION))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tint)
        .whitespace_nowrap()
        .child(text.into())
}
