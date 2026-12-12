//! Never delete: the list of protected folders and patterns, automatic
//! protections and the project folders the scan looks in.

use allclean_engine::RuleKind;
use gpui::{Context, Div, FontWeight, IntoElement, Role, SharedString, div, prelude::*, px};

use crate::app::{Root, trash_name};
use crate::i18n::tr;
use crate::settings::MAX_SKIP_DAYS;
use crate::theme::{Theme, space, text_size};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

impl Root {
    pub(super) fn protection_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("protection")
            .size_full()
            .overflow_y_scroll()
            .child(
            div()
                .p(px(space::XL))
                .max_w(px(820.0))
                .flex()
                .flex_col()
                .gap(px(space::XL))
                .child(kit::page_header(
                    Icon::Shield,
                    theme.brand,
                    tr("Nunca apagar", "Never delete", "Nunca borrar"),
                    tr(
                        "O que estiver aqui nunca aparece na análise e nunca vai para a Lixeira.",
                        &format!(
                            "Anything here never shows up in a scan and never goes to the {}.",
                            trash_name()
                        ),
                        &format!(
                            "Lo que esté aquí nunca aparece en un análisis y nunca va a la {}.",
                            trash_name()
                        ),
                    ),
                    theme,
                ))
                .child(self.protection_content(theme, cx)),
        )
    }

    pub(super) fn protection_content(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let mut rules = kit::panel(theme).flex().flex_col().overflow_hidden();
        if self.settings.rules.is_empty() {
            rules = rules.child(
                div()
                    .p(px(space::L))
                    .text_color(theme.text_secondary)
                    .child(tr(
                        "A lista está vazia.",
                        "The list is empty.",
                        "La lista está vacía.",
                    )),
            );
        }
        for (index, rule) in self.settings.rules.iter().enumerate() {
            if index > 0 {
                rules = rules.child(div().pl(px(44.0)).child(kit::divider(theme)));
            }
            let kind_label = if rule.is_default {
                tr("Padrão", "Default", "Predeterminado")
            } else if rule.kind == RuleKind::Path {
                tr("Pasta", "Folder", "Carpeta")
            } else {
                tr("Padrão de nome", "Name pattern", "Patrón de nombre")
            };
            let glyph = if rule.kind == RuleKind::Path {
                Icon::Folder
            } else {
                Icon::Type
            };
            rules = rules.child(
                div()
                    .px(px(space::L))
                    .py(px(space::S))
                    .flex()
                    .items_center()
                    .gap(px(space::M))
                    .child(
                        div()
                            .w(px(20.0))
                            .child(kit::icon(glyph, 16.0, theme.text_secondary)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .font_family(theme.mono.clone())
                                    .text_size(px(text_size::CALLOUT))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis_middle()
                                    .child(rule.value.clone()),
                            )
                            .when(!rule.note.is_empty(), |d| {
                                d.child(kit::footnote(rule.note.clone(), theme))
                            }),
                    )
                    .child(kit::footnote(kind_label, theme))
                    .child(
                        kit::icon_button(
                            SharedString::from(format!("rule-remove-{index}")),
                            Icon::X,
                            tr(
                                &format!("Tirar {} da lista", rule.value),
                                &format!("Remove {} from the list", rule.value),
                                &format!("Quitar {} de la lista", rule.value),
                            ),
                            theme,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.remove_rule(index, cx))),
                    ),
            );
        }

        let add_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(space::S))
            .child(
                kit::button_with_icon(
                    "add-protected",
                    Icon::Plus,
                    tr(
                        "Adicionar pasta ou arquivo…",
                        "Add folder or file…",
                        "Añadir carpeta o archivo…",
                    ),
                    Kind::Secondary,
                    true,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.pick_protected(cx))),
            )
            .child(
                kit::button(
                    "restore-defaults",
                    tr(
                        "Restaurar padrões",
                        "Restore defaults",
                        "Restaurar predeterminados",
                    ),
                    Kind::Secondary,
                    true,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.restore_default_rules(cx))),
            );

        let pattern_row = div()
            .flex()
            .items_center()
            .gap(px(space::S))
            .child(div().flex_1().max_w(px(360.0)).child(self.pattern.clone()))
            .child(
                kit::button(
                    "add-pattern",
                    tr("Adicionar", "Add", "Añadir"),
                    Kind::Secondary,
                    true,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.add_pattern(cx))),
            );

        let days = self.settings.skip_recent_days;
        let automatic = kit::panel(theme)
            .p(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(
                setting_row(
                    tr(
                        &format!("Pular o que mudou nos últimos {days} dias"),
                        &format!("Skip what changed in the last {days} days"),
                        &format!("Omitir lo que cambió en los últimos {days} días"),
                    ),
                    theme,
                )
                .child(
                    div()
                        .id("skip-days")
                        .role(Role::SpinButton)
                        .aria_label(tr("Dias", "Days", "Días"))
                        .aria_numeric_value(days as f64)
                        .aria_min_numeric_value(0.0)
                        .aria_max_numeric_value(MAX_SKIP_DAYS as f64)
                        .flex()
                        .items_center()
                        .gap(px(space::XS))
                        .child(
                            kit::icon_button(
                                "days-minus",
                                Icon::Minus,
                                tr("Menos um dia", "One day less", "Un día menos"),
                                theme,
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_skip_days(days - 1, cx)),
                            ),
                        )
                        .child(
                            div()
                                .w(px(space::XL))
                                .flex()
                                .justify_center()
                                .font_weight(FontWeight::MEDIUM)
                                .child(days.to_string()),
                        )
                        .child(
                            kit::icon_button(
                                "days-plus",
                                Icon::Plus,
                                tr("Mais um dia", "One day more", "Un día más"),
                                theme,
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.set_skip_days(days + 1, cx)),
                            ),
                        ),
                ),
            )
            .child(kit::divider(theme))
            .child(
                setting_row(
                    tr(
                        "Pular worktrees com mudanças não salvas no git",
                        "Skip worktrees with uncommitted git changes",
                        "Omitir worktrees con cambios sin confirmar en git",
                    ),
                    theme,
                )
                .child(
                    kit::switch(
                        "skip-dirty",
                        self.settings.skip_dirty_worktrees,
                        tr(
                            "Pular worktrees com mudanças",
                            "Skip dirty worktrees",
                            "Omitir worktrees con cambios",
                        ),
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dirty_worktrees(cx))),
                ),
            )
            .child(kit::divider(theme))
            .child(
                setting_row(
                    tr(
                        "Pular caches de apps abertos agora",
                        "Skip caches of apps open right now",
                        "Omitir cachés de apps abiertas ahora",
                    ),
                    theme,
                )
                .child(
                    kit::switch(
                        "skip-running",
                        self.settings.skip_running_apps,
                        tr(
                            "Pular apps abertos",
                            "Skip open apps",
                            "Omitir apps abiertas",
                        ),
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_running_apps(cx))),
                ),
            )
            .child(kit::divider(theme))
            .child(
                setting_row(tr("Ao limpar", "When cleaning", "Al limpiar"), theme).child(
                    div().text_color(theme.text_secondary).child(tr(
                        "Sempre vai para a Lixeira",
                        &format!("Always goes to the {}", trash_name()),
                        &format!("Siempre va a la {}", trash_name()),
                    )),
                ),
            );

        let mut roots = kit::panel(theme).flex().flex_col().overflow_hidden();
        if self.settings.dev_roots.is_empty() {
            roots = roots.child(
                div()
                    .p(px(space::L))
                    .text_color(theme.text_secondary)
                    .child(tr(
                        "Nenhuma pasta de projetos.",
                        "No project folders.",
                        "Ninguna carpeta de proyectos.",
                    )),
            );
        }
        for (index, root) in self.settings.dev_roots.iter().enumerate() {
            if index > 0 {
                roots = roots.child(div().pl(px(44.0)).child(kit::divider(theme)));
            }
            roots = roots.child(
                div()
                    .px(px(space::L))
                    .py(px(space::S))
                    .flex()
                    .items_center()
                    .gap(px(space::M))
                    .child(div().w(px(20.0)).child(kit::icon(
                        Icon::Folder,
                        16.0,
                        theme.text_secondary,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_family(theme.mono.clone())
                            .text_size(px(text_size::CALLOUT))
                            .truncate()
                            .child(root.clone()),
                    )
                    .child(
                        kit::icon_button(
                            SharedString::from(format!("root-remove-{index}")),
                            Icon::X,
                            tr(
                                &format!("Tirar {root} da lista"),
                                &format!("Remove {root} from the list"),
                                &format!("Quitar {root} de la lista"),
                            ),
                            theme,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.remove_dev_root(index, cx)),
                        ),
                    ),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(rules)
            .child(add_row)
            .child(pattern_row)
            .child(kit::footnote(
                tr(
                    "O AllClean pula tudo que estiver aqui e também se recusa a mover esses itens para a Lixeira.",
                    &format!(
                        "AllClean skips everything here and also refuses to move these items to the {}.",
                        trash_name()
                    ), &format!("AllClean omite todo lo que esté aquí y también se niega a mover estos elementos a la {}.", trash_name()),
                ),
                theme,
            ))
            .child(div().pt(px(space::L)).child(kit::section_label(
                tr("Proteções automáticas", "Automatic protections", "Protecciones automáticas"),
                theme,
            )))
            .child(automatic)
            .child(div().pt(px(space::L)).child(kit::section_label(
                tr("Pastas de projetos", "Project folders", "Carpetas de proyectos"),
                theme,
            )))
            .child(roots)
            .child(
                div().flex().child(
                    kit::button_with_icon(
                        "add-dev-root",
                        Icon::Plus,
                        tr("Adicionar pasta de projetos…", "Add project folder…", "Añadir carpeta de proyectos…"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.pick_dev_root(cx))),
                ),
            )
            .child(kit::footnote(
                tr(
                    "Onde procurar worktrees velhas e node_modules parados. Pastas que não existem são ignoradas.",
                    "Where to look for stale worktrees and idle node_modules. Folders that don't exist are skipped.", "Dónde buscar worktrees viejos y node_modules sin uso. Las carpetas que no existen se omiten.",
                ),
                theme,
            ))
    }
}

/// A label on the left and a control on the right.
pub(super) fn setting_row(label: String, _theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(space::L))
        .min_h(px(space::XL + space::S))
        .child(div().flex_1().min_w_0().child(label))
}
