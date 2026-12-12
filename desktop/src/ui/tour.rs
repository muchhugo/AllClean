//! A short presentation the first time AllClean opens: what it does, why nothing is lost,
//! where things are, and whether to start with the computer. It can be skipped at any step
//! and seen again from Settings > About.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, Role, SharedString, deferred, div,
    linear_color_stop, linear_gradient, prelude::*, px,
};

use crate::app::{Root, trash_name};
use crate::i18n::tr;
use crate::theme::{Theme, radius, space, text_size};
use crate::ui::entrance::Pose;
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};
use crate::ui::protection::setting_row;
use crate::ui::settings_page::start_with_computer_label;

/// How many steps the presentation has.
pub const STEPS: usize = 4;
const CARD_WIDTH: f32 = 520.0;
const HERO_HEIGHT: f32 = 168.0;

/// What one step says.
struct Step {
    title: String,
    text: String,
}

fn step(index: usize) -> Step {
    match index {
        0 => Step {
            title: tr(
                "Boas-vindas ao AllClean",
                "Welcome to AllClean",
                "Te damos la bienvenida a AllClean",
            ),
            text: tr(
                "Ele acha caches, restos de apps que você já tirou, pastas de projeto paradas e arquivos esquecidos. Você vê tudo antes e escolhe o que sai.",
                "It finds caches, leftovers from apps you removed, idle project folders and forgotten files. You see everything first and choose what goes.",
                "Encuentra cachés, restos de apps que ya quitaste, carpetas de proyectos sin uso y archivos olvidados. Ves todo antes y eliges qué se va.",
            ),
        },
        1 => Step {
            title: tr(
                "Nada some sem você querer",
                "Nothing disappears unless you want it to",
                "Nada desaparece sin que quieras",
            ),
            text: tr(
                "Por padrão, o que você limpa vai para a Lixeira, então dá para voltar atrás. E o que estiver em Nunca apagar nem aparece na análise.",
                &format!(
                    "By default, what you clean goes to the {}, so you can take it back. And anything in Never delete doesn't even show up in a scan.",
                    trash_name()
                ),
                &format!(
                    "Por defecto, lo que limpias va a la {}, así que puedes recuperarlo. Y lo que esté en Nunca borrar ni aparece en el análisis.",
                    trash_name()
                ),
            ),
        },
        2 => Step {
            title: tr(
                "Tudo na barra lateral",
                "Everything in the sidebar",
                "Todo en la barra lateral",
            ),
            text: tr(
                "Em Limpeza fica tudo o que a análise encontra, de caches a arquivos grandes e duplicados. Em Ferramentas, o Mapa do disco mostra o que mais ocupa. Ajustes fica lá embaixo, perto do disco.",
                "Cleanup holds everything a scan finds, from caches to large files and duplicates. Under Tools, the Disk map shows what takes the most space. Settings sits at the bottom, next to the disk.",
                "En Limpieza está todo lo que encuentra el análisis, de cachés a archivos grandes y duplicados. En Herramientas, el Mapa del disco muestra lo que más ocupa. Ajustes está abajo, junto al disco.",
            ),
        },
        _ => Step {
            title: tr("Tudo pronto", "All set", "Todo listo"),
            text: tr(
                "Se quiser, o AllClean abre junto com o computador e fica quietinho na bandeja, mostrando quanto dá para liberar.",
                "If you like, AllClean can start with the computer and wait quietly in the tray, showing how much you can free.",
                "Si quieres, AllClean puede abrirse con el equipo y esperar tranquilo en la bandeja, mostrando cuánto puedes liberar.",
            ),
        },
    }
}

impl Root {
    pub(super) fn tour_view(
        &self,
        theme: &Theme,
        pose: Pose,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let index = self.tour?;
        let last = index + 1 == STEPS;
        let Step { title, text } = step(index);
        let scrim = theme.window.opacity(0.72);
        let card = kit::floating(theme)
            .id("tour")
            .role(Role::Dialog)
            .aria_label(SharedString::from(title.clone()))
            .w(px(CARD_WIDTH))
            .overflow_hidden()
            .shadow_lg()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(self.tour_hero(index, theme, cx))
            .child(
                div()
                    .p(px(space::XL))
                    .flex()
                    .flex_col()
                    .gap(px(space::S))
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.brand)
                            .child(tr(
                                &format!("Passo {} de {STEPS}", index + 1),
                                &format!("Step {} of {STEPS}", index + 1),
                                &format!("Paso {} de {STEPS}", index + 1),
                            )),
                    )
                    .child(
                        div()
                            .id("tour-title")
                            .role(Role::Heading)
                            .aria_label(SharedString::from(title.clone()))
                            .text_size(px(text_size::HEADING + 2.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(theme.text_secondary)
                            .line_height(px(20.0))
                            .child(text),
                    )
                    .when(last && crate::autostart::SUPPORTED, |d| {
                        d.child(
                            div().pt(px(space::M)).child(
                                kit::panel(theme).px(px(space::L)).py(px(space::S)).child(
                                    setting_row(start_with_computer_label(), theme).child(
                                        kit::switch(
                                            "tour-start-with-computer",
                                            self.starts_with_computer,
                                            start_with_computer_label(),
                                            theme,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.toggle_start_with_computer(cx)
                                            }),
                                        ),
                                    ),
                                ),
                            ),
                        )
                    })
                    .child(self.tour_footer(index, theme, cx)),
            );
        Some(
            deferred(
                div()
                    .id("tour-scrim")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .opacity(pose.page_opacity)
                    .bg(scrim)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().relative().top(px(pose.page_shift)).child(card)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }

    /// The brand-blue picture at the top of each step, with Skip in its corner.
    fn tour_hero(&self, index: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let art: AnyElement = match index {
            0 => kit::brush(84.0, theme.brush_handle, theme.brush_bristles).into_any_element(),
            1 => hero_tiles(&[Icon::Trash, Icon::Shield]).into_any_element(),
            2 => hero_tiles(&[Icon::Gauge, Icon::FileLarge, Icon::Settings]).into_any_element(),
            _ => kit::brand_tile(84.0).into_any_element(),
        };
        let last = index + 1 == STEPS;
        // GPUI clips children to a rectangle, so the picture rounds its own top corners.
        let corner = px(radius::FLOATING - 1.0);
        div()
            .relative()
            .h(px(HERO_HEIGHT))
            .rounded_t(corner)
            .flex()
            .items_center()
            .justify_center()
            .bg(linear_gradient(
                135.0,
                linear_color_stop(theme.icon_start, 0.0),
                linear_color_stop(theme.icon_end, 1.0),
            ))
            .child(
                // A soft light on the upper half, like on the app icon.
                div()
                    .absolute()
                    .inset_0()
                    .rounded_t(corner)
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(gpui::white().opacity(0.16), 0.0),
                        linear_color_stop(gpui::white().opacity(0.0), 0.6),
                    )),
            )
            .child(art)
            .when(!last, |d| {
                let hover = gpui::white().opacity(0.16);
                d.child(
                    div()
                        .id("tour-skip")
                        .focusable()
                        .tab_stop(true)
                        .role(Role::Button)
                        .aria_label(tr("Pular apresentação", "Skip tour", "Omitir presentación"))
                        .absolute()
                        .top(px(space::M))
                        .right(px(space::M))
                        .px(px(space::M))
                        .py(px(space::XS))
                        .rounded_full()
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .focus_visible(|s| s.border_color(gpui::white()))
                        .text_size(px(text_size::CALLOUT))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(gpui::white())
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .on_click(cx.listener(|this, _, window, cx| this.finish_tour(window, cx)))
                        .child(tr("Pular", "Skip", "Omitir")),
                )
            })
    }

    fn tour_footer(&self, index: usize, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let last = index + 1 == STEPS;
        let mut dots = div()
            .id("tour-dots")
            .role(Role::Status)
            .aria_label(tr(
                &format!("Passo {} de {STEPS}", index + 1),
                &format!("Step {} of {STEPS}", index + 1),
                &format!("Paso {} de {STEPS}", index + 1),
            ))
            .flex_1()
            .flex()
            .items_center()
            .gap(px(6.0));
        for dot in 0..STEPS {
            let current = dot == index;
            dots = dots.child(
                div()
                    .h(px(6.0))
                    .w(px(if current { 18.0 } else { 6.0 }))
                    .rounded_full()
                    .bg(if current {
                        theme.brand
                    } else {
                        theme.text.opacity(0.16)
                    }),
            );
        }
        let next = if last {
            tr("Começar", "Get started", "Empezar")
        } else {
            tr("Próximo", "Next", "Siguiente")
        };
        div()
            .pt(px(space::L))
            .flex()
            .items_center()
            .gap(px(space::S))
            .child(dots)
            .when(index > 0, |d| {
                d.child(
                    kit::button(
                        "tour-back",
                        tr("Voltar", "Back", "Atrás"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.tour_step(-1, window, cx))),
                )
            })
            .child(
                kit::button("tour-next", next, Kind::Primary, true, theme)
                    .track_focus(&self.tour_focus)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if last {
                            this.finish_tour(window, cx);
                        } else {
                            this.tour_step(1, window, cx);
                        }
                    })),
            )
    }
}

/// White icon tiles side by side on the blue picture.
fn hero_tiles(glyphs: &[Icon]) -> impl IntoElement {
    let mut row = div().flex().items_center().gap(px(space::L));
    for glyph in glyphs {
        row = row.child(
            div()
                .size(px(64.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(radius::FLOATING - 2.0))
                .bg(gpui::white().opacity(0.16))
                .border_1()
                .border_color(gpui::white().opacity(0.28))
                .child(kit::icon(*glyph, 30.0, gpui::white())),
        );
    }
    row
}
