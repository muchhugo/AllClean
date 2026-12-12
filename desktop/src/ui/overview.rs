//! Overview: the welcome panel before the first scan, then the total and one row per category.

use allclean_engine::Category;
use gpui::{Context, FontWeight, IntoElement, Role, SharedString, div, prelude::*, px};

use crate::app::{CATEGORIES, Page, Root, category_icon, category_subtitle, category_title};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind, icon};

/// Widest the overview grows, like the Mac's.
const MAX_WIDTH: f32 = 820.0;

impl Root {
    pub(super) fn overview(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let summary = if self.never_scanned() && !self.scanning {
            self.welcome(theme, cx).into_any_element()
        } else {
            self.results(theme, cx).into_any_element()
        };
        div()
            .id("overview")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .p(px(space::XXL))
                    .max_w(px(MAX_WIDTH))
                    .flex()
                    .flex_col()
                    .gap(px(space::XL))
                    .child(summary)
                    .when(self.scan_failed && !self.scanning, |d| {
                        d.child(
                            kit::panel(theme)
                                .p(px(space::M))
                                .flex()
                                .items_center()
                                .gap(px(space::M))
                                .child(icon(Icon::Alert, 16.0, theme.warning))
                                .child(
                                    div().flex_1().text_size(px(text_size::CALLOUT)).child(tr(
                                        "A análise não terminou. Tente de novo; se continuar, abra uma issue no GitHub do projeto.",
                                        "The scan didn't finish. Try again; if it keeps happening, open an issue on the project's GitHub.", "El análisis no terminó. Inténtalo de nuevo; si sigue pasando, abre un issue en el GitHub del proyecto.",
                                    )),
                                )
                                .child(
                                    kit::button("retry-scan", tr("Analisar de novo", "Scan again", "Analizar de nuevo"), Kind::Secondary, true, theme)
                                        .on_click(cx.listener(|this, _, _, cx| this.scan(cx))),
                                ),
                        )
                    })
                    .when(!self.never_scanned() || self.scanning, |d| {
                        d.child(self.category_rows(theme, cx))
                    }),
            )
    }

    fn scan_button(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let label = if self.never_scanned() {
            if cfg!(windows) {
                tr("Analisar o PC", "Scan this PC", "Analizar este PC")
            } else {
                tr(
                    "Analisar o computador",
                    "Scan this computer",
                    "Analizar este equipo",
                )
            }
        } else {
            tr("Analisar de novo", "Scan again", "Analizar de nuevo")
        };
        kit::button_with_icon(
            "scan",
            Icon::Search,
            label,
            Kind::Primary,
            !self.scanning,
            theme,
        )
        .aria_keyshortcuts("Control+R")
        .on_click(cx.listener(|this, _, _, cx| this.scan(cx)))
    }

    fn welcome(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        kit::brand_panel(theme)
            .p(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::XL))
            .child(kit::brand_tile(88.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::S))
                    .child(
                        div()
                            .id("welcome-title")
                            .role(Role::Heading)
                            .text_size(px(text_size::HEADING))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr(
                                "Encontre o que você pode mover à Lixeira",
                                &format!("Find what you can move to the {}", crate::app::trash_name_en()), &format!("Encuentra lo que puedes mover a la {}", crate::app::trash_name_es()),
                            )),
                    )
                    .child(div().text_color(theme.text_secondary).child(tr(
                        "O AllClean olha caches, restos de apps, pastas de projetos e Downloads. Nada é removido sem a sua confirmação.",
                        "AllClean looks at caches, app leftovers, project folders and Downloads. Nothing is removed without your confirmation.", "AllClean revisa cachés, restos de apps, carpetas de proyectos y Descargas. No se elimina nada sin tu confirmación.",
                    )))
                    .child(div().pt(px(space::S)).flex().child(self.scan_button(theme, cx))),
            )
    }

    fn results(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = if self.scanning {
            tr("Analisando", "Scanning", "Analizando")
        } else {
            tr(
                "Espaço que dá para liberar",
                "Space you can free",
                "Espacio que puedes liberar",
            )
        };
        let total = i18n::bytes(self.total());
        let big = if self.scanning {
            div()
                .id("scan-progress")
                .h(px(56.0))
                .flex()
                .items_center()
                .gap(px(space::M))
                .role(Role::Status)
                .aria_label(SharedString::from(self.progress.clone()))
                .child(kit::spinner("scan-spinner", theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_family(theme.mono.clone())
                        .text_size(px(text_size::CALLOUT))
                        .text_color(theme.text_secondary)
                        .text_ellipsis_middle()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(if self.progress.is_empty() {
                            tr("Começando…", "Starting…", "Empezando…")
                        } else {
                            self.progress.clone()
                        }),
                )
        } else {
            div()
                .id("scan-total")
                .aria_label(tr(
                    &format!("{total} para liberar"),
                    &format!("{total} can be freed"),
                    &format!("{total} para liberar"),
                ))
                .text_size(px(text_size::HERO))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.brand)
                .child(total)
        };
        let action = if self.scanning {
            kit::button(
                "cancel-scan",
                tr("Cancelar", "Cancel", "Cancelar"),
                Kind::Secondary,
                true,
                theme,
            )
            .aria_keyshortcuts("Escape")
            .on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx)))
            .into_any_element()
        } else {
            self.scan_button(theme, cx).into_any_element()
        };
        kit::brand_panel(theme)
            .p(px(space::XL))
            .flex()
            .flex_col()
            .gap(px(space::S))
            .child(
                div()
                    .text_size(px(text_size::CALLOUT))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if theme.dark {
                        theme.brand
                    } else {
                        theme.brand_deep
                    })
                    .child(heading),
            )
            .child(big)
            .child(
                div()
                    .pt(px(space::XS))
                    .flex()
                    .items_center()
                    .gap(px(space::M))
                    .child(action)
                    .when_some(self.last_scan.filter(|_| !self.scanning), |d, last| {
                        d.child(
                            div()
                                .text_size(px(text_size::CALLOUT))
                                .text_color(theme.text_secondary)
                                .child(tr(
                                    &format!(
                                        "Última análise {}, em {} s.",
                                        i18n::relative(last),
                                        self.last_scan_secs
                                    ),
                                    &format!(
                                        "Last scan {}, took {} s.",
                                        i18n::relative(last),
                                        self.last_scan_secs
                                    ),
                                    &format!(
                                        "Último análisis {}, en {} s.",
                                        i18n::relative(last),
                                        self.last_scan_secs
                                    ),
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .text_size(px(text_size::CALLOUT))
                    .text_color(theme.text_secondary)
                    .child(tr(
                        "Nada sai sem você escolher. O que você marcar vai para a Lixeira.",
                        &format!(
                            "Nothing leaves unless you choose it. What you check goes to the {}.",
                            crate::app::trash_name_en()
                        ),
                        &format!(
                            "No se va nada sin que lo elijas. Lo que marques va a la {}.",
                            crate::app::trash_name_es()
                        ),
                    )),
            )
    }

    fn category_rows(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let largest = CATEGORIES
            .iter()
            .map(|c| self.total_in(*c))
            .max()
            .unwrap_or(0);
        let mut list = kit::panel(theme).flex().flex_col().overflow_hidden();
        for (index, category) in CATEGORIES.into_iter().enumerate() {
            if index > 0 {
                list = list.child(div().pl(px(58.0)).child(kit::divider(theme)));
            }
            list = list.child(self.category_row(category, largest, theme, cx));
        }
        list
    }

    fn category_row(
        &self,
        category: Category,
        largest: u64,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let size = self.total_in(category);
        let count = self.items_in(category).count();
        let trailing = if self.scanning && size == 0 {
            "…".to_string()
        } else if count == 0 {
            tr("Nada encontrado", "Nothing found", "No se encontró nada")
        } else {
            format!(
                "{} · {}",
                i18n::bytes(size),
                i18n::count(
                    count,
                    ("item", "itens"),
                    ("item", "items"),
                    ("elemento", "elementos"),
                )
            )
        };
        let title = category_title(category);
        let hover = theme.text.opacity(0.04);
        div()
            .id(SharedString::from(format!("row-{category:?}")))
            .focusable()
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(SharedString::from(format!("{title}, {trailing}")))
            .aria_description(tr(
                "Abre a lista de itens",
                "Opens the item list",
                "Abre la lista de elementos",
            ))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|s| s.border_color(theme.brand))
            .px(px(space::L))
            .py(px(space::M))
            .flex()
            .items_center()
            .gap(px(space::M))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| this.open(Page::Category(category), cx)))
            .child(kit::icon_tile(
                category_icon(category),
                theme.tint(category),
                30.0,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::XS))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(space::S))
                            .child(div().font_weight(FontWeight::MEDIUM).child(title))
                            .child(
                                div()
                                    .text_size(px(text_size::CALLOUT))
                                    .text_color(if size > 0 {
                                        theme.text
                                    } else {
                                        theme.text_secondary
                                    })
                                    .child(trailing),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .child(category_subtitle(category)),
                    )
                    .child(div().pt(px(2.0)).child(kit::share_bar(
                        size,
                        largest,
                        theme.tint(category),
                        theme,
                    ))),
            )
            .child(icon(Icon::ChevronRight, 14.0, theme.text_tertiary))
    }
}
