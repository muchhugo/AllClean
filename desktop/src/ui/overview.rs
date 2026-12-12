//! Overview: the brush orb before the first scan and while one runs, then the total and
//! one row per category.

use allclean_engine::Category;
use gpui::{
    Context, Div, FontWeight, IntoElement, Role, SharedString, Stateful, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};

use crate::app::{CATEGORIES, Page, Root, category_icon, category_subtitle, category_title};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind, icon};
use crate::ui::orb;

/// Widest the overview grows, like the Mac's.
const MAX_WIDTH: f32 = 880.0;
/// The orb's disc on the welcome and scanning views.
const ORB_SIZE: f32 = 124.0;

impl Root {
    pub(super) fn overview(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        // Before the first scan, and during any scan, the orb is the whole page.
        let centered = self.scanning || self.never_scanned();
        let main = if self.scanning {
            self.scanning_view(theme, cx).into_any_element()
        } else if self.never_scanned() {
            self.welcome(theme, cx).into_any_element()
        } else {
            self.results(theme, cx).into_any_element()
        };
        let notice =
            (self.scan_failed && !self.scanning).then(|| self.scan_failed_notice(theme, cx));
        div()
            .id("overview")
            .relative()
            .size_full()
            .overflow_y_scroll()
            .child(backdrop(theme))
            .child(
                div()
                    .w_full()
                    .when(centered, |d| d.min_h_full())
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(centered, |d| d.justify_center())
                    .child(
                        div()
                            .w_full()
                            .p(px(space::XXL))
                            .max_w(px(MAX_WIDTH))
                            .flex()
                            .flex_col()
                            .gap(px(space::XL))
                            .child(main)
                            .children(notice)
                            .when(!centered, |d| d.child(self.category_rows(theme, cx))),
                    ),
            )
    }

    fn scan_failed_notice(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        kit::panel(theme)
            .p(px(space::M))
            .flex()
            .items_center()
            .gap(px(space::M))
            .child(icon(Icon::Alert, 16.0, theme.warning))
            .child(
                div().flex_1().text_size(px(text_size::CALLOUT)).child(tr(
                    "A análise não terminou. Tente de novo; se continuar, abra uma issue no GitHub do projeto.",
                    "The scan didn't finish. Try again; if it keeps happening, open an issue on the project's GitHub.",
                    "El análisis no terminó. Inténtalo de nuevo; si sigue pasando, abre un issue en el GitHub del proyecto.",
                )),
            )
            .child(
                kit::button(
                    "retry-scan",
                    tr("Analisar de novo", "Scan again", "Analizar de nuevo"),
                    Kind::Secondary,
                    true,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.scan(cx))),
            )
    }

    fn scan_button(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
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
        let title = if cfg!(windows) {
            tr(
                "Deixe o seu PC leve de novo",
                "Make your PC feel light again",
                "Deja tu PC ligero otra vez",
            )
        } else {
            tr(
                "Deixe o seu computador leve de novo",
                "Make your computer feel light again",
                "Deja tu equipo ligero otra vez",
            )
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::L))
            .child(orb::orb(
                "welcome-orb",
                ORB_SIZE,
                false,
                "AllClean",
                theme,
                cx.reduce_motion(),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S))
                    .child(
                        div()
                            .id("welcome-title")
                            .role(Role::Heading)
                            .aria_label(SharedString::from(title.clone()))
                            .text_size(px(text_size::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_center()
                            .child(title),
                    )
                    .child(
                        div()
                            .max_w(px(500.0))
                            .text_center()
                            .text_color(theme.text_secondary)
                            .child(tr(
                                "O AllClean procura caches, restos de apps, pastas de projetos e Downloads esquecidos. Nada é removido sem a sua confirmação.",
                                "AllClean looks for caches, app leftovers, project folders and forgotten Downloads. Nothing is removed without your confirmation.",
                                "AllClean busca cachés, restos de apps, carpetas de proyectos y Descargas olvidadas. No se elimina nada sin tu confirmación.",
                            )),
                    ),
            )
            .child(
                div()
                    .pt(px(space::S))
                    .child(self.big_scan_button(theme, cx)),
            )
            .child(
                div()
                    .pt(px(space::L))
                    .w_full()
                    .max_w(px(680.0))
                    .flex()
                    .gap(px(space::M))
                    .child(feature(
                        Icon::Trash,
                        tr("Caches e logs", "Caches and logs", "Cachés y registros"),
                        tr(
                            "De apps, navegadores e ferramentas de IA.",
                            "From apps, browsers and AI tools.",
                            "De apps, navegadores y herramientas de IA.",
                        ),
                        theme,
                    ))
                    .child(feature(
                        Icon::AppDashed,
                        tr("Restos de apps", "App leftovers", "Restos de apps"),
                        tr(
                            "Pastas de apps que você já desinstalou.",
                            "Folders from apps you already uninstalled.",
                            "Carpetas de apps que ya desinstalaste.",
                        ),
                        theme,
                    ))
                    .child(feature(
                        Icon::Hammer,
                        tr(
                            "Projetos e Downloads",
                            "Projects and Downloads",
                            "Proyectos y Descargas",
                        ),
                        tr(
                            "node_modules parados, worktrees velhas e instaladores esquecidos.",
                            "Idle node_modules, stale worktrees and forgotten installers.",
                            "node_modules sin uso, worktrees viejos e instaladores olvidados.",
                        ),
                        theme,
                    )),
            )
    }

    /// The large rounded button that starts the first scan.
    fn big_scan_button(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        self.scan_button(theme, cx)
            .h(px(kit::CONTROL_HEIGHT + space::M))
            .px(px(space::XL))
            .rounded_full()
            .text_size(px(text_size::SECTION))
    }

    fn scanning_view(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let title = if cfg!(windows) {
            tr(
                "Analisando o seu PC",
                "Scanning your PC",
                "Analizando tu PC",
            )
        } else {
            tr(
                "Analisando o seu computador",
                "Scanning your computer",
                "Analizando tu equipo",
            )
        };
        let progress = if self.progress.is_empty() {
            tr("Começando…", "Starting…", "Empezando…")
        } else {
            self.progress.clone()
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::L))
            .child(orb::orb(
                "scan-orb",
                ORB_SIZE,
                true,
                tr("Analisando", "Scanning", "Analizando"),
                theme,
                cx.reduce_motion(),
            ))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S))
                    .child(
                        div()
                            .id("scan-title")
                            .role(Role::Heading)
                            .text_size(px(text_size::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .id("scan-progress")
                            .role(Role::Status)
                            .aria_label(SharedString::from(progress.clone()))
                            .w_full()
                            .max_w(px(520.0))
                            .flex()
                            .justify_center()
                            .font_family(theme.mono.clone())
                            .text_size(px(text_size::CALLOUT))
                            .text_color(theme.text_secondary)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis_middle()
                            .child(progress),
                    ),
            )
            .child(
                kit::button(
                    "cancel-scan",
                    tr("Cancelar", "Cancel", "Cancelar"),
                    Kind::Secondary,
                    true,
                    theme,
                )
                .aria_keyshortcuts("Escape")
                .on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx))),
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

/// A soft wash of the brand color behind the top of the page.
fn backdrop(theme: &Theme) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(360.0))
        .bg(linear_gradient(
            180.0,
            linear_color_stop(
                theme.brand.opacity(if theme.dark { 0.12 } else { 0.08 }),
                0.0,
            ),
            linear_color_stop(theme.brand.opacity(0.0), 1.0),
        ))
}

/// One of the three things AllClean looks at, under the start button.
fn feature(glyph: Icon, title: String, detail: String, theme: &Theme) -> impl IntoElement {
    kit::panel(theme)
        .flex_1()
        .min_w_0()
        .p(px(space::L))
        .flex()
        .flex_col()
        .gap(px(space::S))
        .shadow_xs()
        .child(kit::icon_tile(glyph, theme.brand, 32.0))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(
            div()
                .text_size(px(text_size::CALLOUT))
                .text_color(theme.text_secondary)
                .child(detail),
        )
}
