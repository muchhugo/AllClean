//! Startup apps: what opens by itself when the person signs in, split into theirs and the
//! ones for everyone, each with a switch when it can be changed from here.

use allclean_engine::Category;
use allclean_engine::startup::{StartupItem, StartupScope};
use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, img, prelude::*, px};

use crate::app::{Phase, Root, startup_title};
use crate::i18n::tr;
use crate::theme::{Theme, radius, space, text_size};
use crate::tools::startup::can_switch;
use crate::ui::category::ROW_HEIGHT;
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

const APP_ICON: f32 = 32.0;
/// Room for the state text and the switch, so switches line up.
const SWITCH_COLUMN: f32 = 150.0;

impl Root {
    pub(super) fn startup_page(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .child(
                kit::page_header(
                    Icon::Power,
                    theme.tint(Category::Orphans),
                    startup_title(),
                    tr(
                        "O que abre sozinho quando você entra. Desligar não apaga nada e dá para ligar de novo.",
                        "What opens by itself when you sign in. Turning one off deletes nothing and can be undone.",
                        "Lo que se abre solo al iniciar sesión. Desactivarlo no borra nada y se puede volver a activar.",
                    ),
                    theme,
                )
                .child(
                    kit::controls_row().child(div().flex_1()).child(
                        kit::button_with_icon(
                            "startup-refresh",
                            Icon::RotateCw,
                            tr("Atualizar", "Refresh", "Actualizar"),
                            Kind::Secondary,
                            true,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.load_startup(cx))),
                    ),
                ),
            );

        let listed = self.startup.phase == Phase::Loaded
            && self.startup.supported
            && !self.startup.items.is_empty();
        let body = if listed {
            let mut list = div()
                .id("startup-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(space::XL))
                .flex()
                .flex_col();
            for scope in [StartupScope::User, StartupScope::System] {
                let items = self.startup.in_scope(scope);
                if !items.is_empty() {
                    list = list.child(self.startup_section(scope, &items, theme, cx));
                }
            }
            list.into_any_element()
        } else {
            self.startup_state(theme, cx).into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(kit::divider(theme))
            .child(body)
    }

    fn startup_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let message = kit::state_message(theme);
        match self.startup.phase {
            Phase::Idle | Phase::Loading => message
                .child(kit::spinner("startup-spinner", theme))
                .child(kit::state_title(
                    tr(
                        "Vendo o que abre com o computador…",
                        "Looking at what opens with the computer…",
                        "Revisando lo que se abre con el equipo…",
                    ),
                    theme,
                )),
            Phase::Failed => message
                .child(kit::state_icon(Icon::Alert, theme.warning))
                .child(kit::state_title(
                    tr(
                        "Não deu para ler os aplicativos de inicialização.",
                        "The startup apps couldn't be read.",
                        "No se pudieron leer las aplicaciones de inicio.",
                    ),
                    theme,
                ))
                .child(kit::state_action(
                    kit::button(
                        "retry-startup",
                        tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.load_startup(cx))),
                )),
            Phase::Loaded if !self.startup.supported => message
                .child(kit::state_icon(Icon::Power, theme.text_secondary))
                .child(kit::state_title(
                    tr(
                        "Este sistema não mostra os aplicativos de inicialização.",
                        "This system doesn't show its startup apps.",
                        "Este sistema no muestra sus aplicaciones de inicio.",
                    ),
                    theme,
                )),
            Phase::Loaded => message
                .child(kit::state_brush(theme))
                .child(kit::state_title(
                    tr(
                        "Nada abre sozinho",
                        "Nothing opens by itself",
                        "Nada se abre solo",
                    ),
                    theme,
                ))
                .child(kit::state_detail(tr(
                    "Nenhum programa começa junto com o computador.",
                    "No program starts with the computer.",
                    "Ningún programa empieza con el equipo.",
                ))),
        }
    }

    fn startup_section(
        &self,
        scope: StartupScope,
        items: &[&StartupItem],
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (glyph, title, note) = match scope {
            StartupScope::User => (
                Icon::User,
                tr("Só para você", "Just for you", "Solo para ti"),
                None,
            ),
            StartupScope::System => (
                Icon::Users,
                tr(
                    "Para todos no computador",
                    "For everyone on the computer",
                    "Para todos en el equipo",
                ),
                items.iter().any(|i| !can_switch(i)).then(|| {
                    tr(
                        "Alguns só podem ser mudados por um administrador.",
                        "Some can only be changed by an administrator.",
                        "Algunos solo los puede cambiar un administrador.",
                    )
                }),
            ),
        };
        let heading = div()
            .px(px(space::XL))
            .pt(px(space::L))
            .pb(px(space::S))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::S))
                    .child(kit::icon(glyph, 15.0, theme.text_secondary))
                    .child(kit::section_label(title, theme))
                    .child(kit::footnote(items.len().to_string(), theme)),
            )
            .children(note.map(|n| kit::footnote(n, theme)));
        let mut section = div().flex().flex_col().child(heading);
        for item in items {
            section = section.child(self.startup_row(item, theme, cx));
        }
        section
    }

    fn startup_row(
        &self,
        item: &StartupItem,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let detail = item
            .program
            .clone()
            .unwrap_or_else(|| item.location.clone());
        let hover = theme.text.opacity(0.035);
        div()
            .id(SharedString::from(format!("startup:{}", item.id)))
            .w_full()
            .h(px(ROW_HEIGHT + space::S))
            .flex_none()
            .hover(move |s| s.bg(hover))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .child(self.startup_icon(item, theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::S))
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(item.name.clone()),
                            )
                            .when(item.program_missing, |d| {
                                d.child(kit::tag(
                                    tr(
                                        "Programa não existe mais",
                                        "Program is gone",
                                        "El programa ya no existe",
                                    ),
                                    theme.warning,
                                ))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(detail),
                    ),
            )
            .child(self.startup_control(item, theme, cx))
    }

    /// The picture of the app the item starts, or a generic power tile.
    fn startup_icon(&self, item: &StartupItem, theme: &Theme) -> AnyElement {
        let tint = theme.tint(Category::Orphans);
        let generic = move || kit::icon_tile(Icon::Power, tint, APP_ICON).into_any_element();
        match item
            .app_icon
            .as_deref()
            .and_then(|path| self.app_icons.get(path))
        {
            Some(source) => img(source)
                .size(px(APP_ICON))
                .flex_none()
                .rounded(px(radius::CONTROL - 2.0))
                .with_fallback(generic)
                .into_any_element(),
            None => generic(),
        }
    }

    /// The switch with its state, or why there is none.
    fn startup_control(
        &self,
        item: &StartupItem,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let column = div()
            .w(px(SWITCH_COLUMN))
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(space::S));
        if !can_switch(item) {
            let reason = if item.needs_admin {
                tr(
                    "Precisa de administrador",
                    "Needs an administrator",
                    "Necesita administrador",
                )
            } else {
                tr("Só para ver", "View only", "Solo lectura")
            };
            return column
                .child(kit::icon(Icon::Lock, 13.0, theme.text_tertiary))
                .child(kit::footnote(reason, theme));
        }
        let state = if item.enabled {
            tr("Ligado", "On", "Activado")
        } else {
            tr("Desligado", "Off", "Desactivado")
        };
        let control = if self.startup.changing.contains(&item.id) {
            kit::spinner(
                SharedString::from(format!("startup-busy:{}", item.id)),
                theme,
            )
            .into_any_element()
        } else {
            let id = item.id.clone();
            let on = item.enabled;
            kit::switch(
                SharedString::from(format!("startup-switch:{}", item.id)),
                on,
                item.name.clone(),
                theme,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_startup_enabled(&id, !on, cx)))
            .into_any_element()
        };
        column.child(kit::footnote(state, theme)).child(control)
    }
}
