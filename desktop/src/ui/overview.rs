//! Overview: the brush orb before the first scan and while one runs, then what can be freed,
//! a chart by kind and a card for each kind.

use allclean_engine::Category;
use gpui::{
    Context, Div, FontWeight, IntoElement, Role, SharedString, Stateful, div, linear_color_stop,
    linear_gradient, prelude::*, px,
};

use crate::app::{
    CATEGORIES, Confirm, Page, Root, category_icon, category_subtitle, category_title, group_icon,
    group_page,
};
use crate::i18n::{self, tr};
use crate::settings::{ScanGroup, ScanMode};
use crate::theme::{Theme, space, text_size};
use crate::tools::deep_scan::GroupState;
use crate::tools::freeable::Freeable;
use crate::ui::chart::Slice;
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind, icon};
use crate::ui::orb;

/// Widest the overview grows, like the Mac's.
const MAX_WIDTH: f32 = 880.0;
/// The orb's disc on the welcome and scanning views.
const ORB_SIZE: f32 = 124.0;
/// The chart of what a scan found.
const CHART_SIZE: f32 = 168.0;
/// Line height of the one-line explanation on each category card.
const SUBTITLE_LINE: f32 = 15.0;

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
                            .when(!centered, |d| d.child(self.category_cards(theme, cx))),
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
            !self.scan_busy(),
            theme,
        )
        .aria_keyshortcuts("Control+R")
        .on_click(cx.listener(|this, _, _, cx| this.scan(cx)))
    }

    /// Quick, full or custom: the mode the scan buttons and the shortcut use.
    fn mode_picker(&self, theme: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut picker = kit::segments(
            "scan-mode",
            tr("Tipo de análise", "Kind of scan", "Tipo de análisis"),
            theme,
        );
        for mode in ScanMode::ALL {
            picker = picker.child(
                kit::segment(
                    SharedString::from(format!("scan-mode-{mode:?}")),
                    mode.title(),
                    self.settings.scan_mode == mode,
                    theme,
                )
                .aria_description(mode.detail())
                .on_click(cx.listener(move |this, _, _, cx| this.set_scan_mode(mode, cx))),
            );
        }
        picker
    }

    /// The groups a custom scan may add, each a checkbox with its name.
    fn custom_groups(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(space::L))
            .gap_y(px(space::S));
        for group in ScanGroup::SHOWN {
            let on = self.settings.custom_scan.contains(group);
            let title = group.title();
            row = row.child(
                div()
                    .id(SharedString::from(format!("custom-{group:?}")))
                    .flex()
                    .items_center()
                    .gap(px(space::S))
                    .cursor_pointer()
                    .child(kit::checkbox(
                        SharedString::from(format!("custom-box-{group:?}")),
                        on,
                        true,
                        title.clone(),
                        theme,
                    ))
                    .child(div().text_size(px(text_size::CALLOUT)).child(title))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.toggle_custom_group(group, cx)),
                    ),
            );
        }
        row
    }

    /// While the groups after the quick part run: which one, how far, and Cancel.
    fn deep_progress(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let group = self.deep.running()?;
        let (step, total) = self.deep.step();
        let doing = match group {
            ScanGroup::Branches => tr(
                "Olhando branches e worktrees",
                "Checking branches and worktrees",
                "Revisando ramas y worktrees",
            ),
            ScanGroup::LargeFiles => tr(
                "Procurando arquivos grandes",
                "Looking for large files",
                "Buscando archivos grandes",
            ),
            ScanGroup::Duplicates => tr(
                "Procurando duplicados",
                "Looking for duplicates",
                "Buscando duplicados",
            ),
        };
        let status = tr(
            &format!("{doing} · {step} de {total}"),
            &format!("{doing} · {step} of {total}"),
            &format!("{doing} · {step} de {total}"),
        );
        let detail = self.group_progress(group).to_string();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(space::XS))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(space::M))
                        .child(
                            div()
                                .id("deep-status")
                                .role(Role::Status)
                                .aria_label(SharedString::from(status.clone()))
                                .flex()
                                .items_center()
                                .gap(px(space::S))
                                .text_size(px(text_size::CALLOUT))
                                .font_weight(FontWeight::MEDIUM)
                                .child(kit::spinner("deep-spinner", theme))
                                .child(status),
                        )
                        .child(
                            kit::button(
                                "cancel-deep",
                                tr("Cancelar", "Cancel", "Cancelar"),
                                Kind::Secondary,
                                true,
                                theme,
                            )
                            .aria_keyshortcuts("Escape")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_scan(cx))),
                        ),
                )
                .child(
                    div()
                        .h(px(SUBTITLE_LINE))
                        .w_full()
                        .font_family(theme.mono.clone())
                        .text_size(px(text_size::CAPTION))
                        .text_color(theme.text_tertiary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis_middle()
                        .child(detail),
                ),
        )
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
            .child(self.welcome_orb(theme, cx))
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
                    .pt(px(space::XS))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(space::S))
                    .child(self.mode_picker(theme, cx))
                    .child(
                        div()
                            .max_w(px(500.0))
                            .text_center()
                            .text_size(px(text_size::CALLOUT))
                            .text_color(theme.text_secondary)
                            .child(self.settings.scan_mode.detail()),
                    )
                    .when(self.settings.scan_mode == ScanMode::Custom, |d| {
                        d.child(self.custom_groups(theme, cx))
                    }),
            )
            .child(
                div()
                    .pt(px(space::XS))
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

    /// The resting orb. It grows softly into place while the window's entrance plays,
    /// inside a box of its final size so nothing around it moves.
    fn welcome_orb(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let grow = self
            .entrance
            .and_then(|entrance| entrance.pose())
            .map_or(1.0, |pose| pose.grow);
        div()
            .size(px(orb::frame_side(ORB_SIZE, false)))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .opacity(grow.powi(4))
            .child(orb::orb(
                "welcome-orb",
                ORB_SIZE * grow,
                false,
                "AllClean",
                theme,
                cx.reduce_motion(),
            ))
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
        // Cleanup and scan groups together; the line under it shows the two apart. It grows
        // as each group of a full scan finishes.
        let freeable = self.freeable();
        let total = freeable.total();
        let shown_total = i18n::bytes(total);
        let heading = if total > 0 {
            tr("Você pode liberar", "You can free", "Puedes liberar")
        } else {
            tr(
                "Tudo limpo por aqui",
                "All clean here",
                "Todo limpio por aquí",
            )
        };
        let permanent = self.settings.cleanup_mode.is_permanent();
        // While something is being cleaned, the brush sweeps where the chart was.
        let visual = if self.trashing {
            orb::orb(
                "trash-orb",
                CHART_SIZE * 0.6,
                true,
                if permanent {
                    tr("Apagando", "Deleting", "Borrando")
                } else {
                    tr(
                        "Movendo à Lixeira",
                        &format!("Moving to the {}", crate::app::trash_name_en()),
                        &format!("Moviendo a la {}", crate::app::trash_name_es()),
                    )
                },
                theme,
                cx.reduce_motion(),
            )
            .into_any_element()
        } else {
            self.donut(CHART_SIZE, theme, cx).into_any_element()
        };
        kit::brand_panel(theme)
            .p(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::XXL))
            .child(
                div()
                    .size(px(CHART_SIZE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(visual),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::S))
                    .child(
                        div()
                            .text_size(px(text_size::SECTION))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.text_secondary)
                            .child(heading),
                    )
                    .child(
                        div()
                            .id("scan-total")
                            .aria_label(tr(
                                &format!("{shown_total} para liberar"),
                                &format!("{shown_total} can be freed"),
                                &format!("{shown_total} para liberar"),
                            ))
                            .text_size(px(text_size::HERO))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.brand)
                            .child(shown_total),
                    )
                    .when(freeable.review() > 0, |d| {
                        d.child(freeable_split(&freeable, theme))
                    })
                    .when(freeable.needs_admin > 0, |d| {
                        d.child(needs_admin_line(freeable.needs_admin, theme))
                    })
                    .child(
                        div()
                            .text_size(px(text_size::CALLOUT))
                            .text_color(theme.text_secondary)
                            .child(self.summary_line()),
                    )
                    .children(self.clean_all(theme, cx))
                    .child(self.scan_controls(theme, cx))
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_tertiary)
                            .child(if permanent {
                                tr(
                                    "Modo permanente: os itens confirmados não passam pela Lixeira. Não dá para desfazer.",
                                    &format!(
                                        "Permanent mode: confirmed items skip the {}. This can’t be undone.",
                                        crate::app::trash_name_en()
                                    ),
                                    &format!(
                                        "Modo permanente: los elementos confirmados no pasan por la {}. No se puede deshacer.",
                                        crate::app::trash_name_es()
                                    ),
                                )
                            } else {
                                tr(
                                    "Os itens confirmados vão para a Lixeira. O espaço só é liberado ao esvaziá-la.",
                                    &format!(
                                        "Confirmed items go to the {}. Disk space is freed only when you empty it.",
                                        crate::app::trash_name_en()
                                    ),
                                    &format!(
                                        "Los elementos confirmados van a la {}. El espacio solo se libera al vaciarla.",
                                        crate::app::trash_name_es()
                                    ),
                                )
                            }),
                    ),
            )
    }

    /// One button for everything ticked in the cleanup categories. It asks first, with each
    /// category and its size. The scan groups never join it: their files wait on their pages.
    fn clean_all(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let chosen = self.chosen_by_category();
        if chosen.is_empty() {
            return None;
        }
        let size = i18n::bytes(chosen.iter().map(|(_, _, size)| size).sum());
        let button = kit::button_with_icon(
            "clean-all",
            Icon::Sparkles,
            tr(
                &format!("Revisar e limpar o que está marcado ({size})"),
                &format!("Review and clean what's ticked ({size})"),
                &format!("Revisar y limpiar lo marcado ({size})"),
            ),
            Kind::Primary,
            !chosen.is_empty() && !self.trashing,
            theme,
        )
        .on_click(
            cx.listener(|this, _, window, cx| this.ask_confirm(Confirm::AllChosen, window, cx)),
        );
        Some(
            div()
                .pt(px(space::S))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(space::XS))
                .child(button)
                .child(
                    div()
                        .text_size(px(text_size::CAPTION))
                        .text_color(theme.text_secondary)
                        .child(tr(
                            "Mostra cada grupo antes de limpar. Arquivos grandes e duplicados ficam de fora.",
                            "Shows each group before cleaning. Large files and duplicates stay out.",
                            "Muestra cada grupo antes de limpiar. Los archivos grandes y los duplicados quedan fuera.",
                        )),
                ),
        )
    }

    /// Under the total: "Scan again" with the mode picker, or the groups still running.
    fn scan_controls(&self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let controls = div().pt(px(space::S)).flex().flex_col().gap(px(space::S));
        if let Some(progress) = self.deep_progress(theme, cx) {
            return controls.child(progress);
        }
        controls
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(space::M))
                    .child(self.scan_button(theme, cx))
                    .child(self.mode_picker(theme, cx)),
            )
            .when(self.settings.scan_mode == ScanMode::Custom, |d| {
                d.child(
                    div()
                        .text_size(px(text_size::CAPTION))
                        .text_color(theme.text_secondary)
                        .child(ScanMode::Custom.detail()),
                )
                .child(self.custom_groups(theme, cx))
            })
    }

    /// How many items in how many kinds, and when the scan ran.
    fn summary_line(&self) -> String {
        let when = self.last_scan.map(i18n::relative).unwrap_or_default();
        let scan = self.last_scan_mode.scan_name();
        let count = self.cleanup_item_count();
        if count == 0 {
            return tr(
                &format!("A última {scan} ({when}) não achou caches nem lixo para limpar."),
                &format!("The last {scan} ({when}) found no caches or junk to clean."),
                &format!("El último {scan} ({when}) no encontró cachés ni basura que limpiar."),
            );
        }
        let items = i18n::count(
            count,
            ("item", "itens"),
            ("item", "items"),
            ("elemento", "elementos"),
        );
        let kinds = CATEGORIES.iter().filter(|c| self.total_in(**c) > 0).count();
        let groups = i18n::count(
            kinds,
            ("grupo", "grupos"),
            ("group", "groups"),
            ("grupo", "grupos"),
        );
        let secs = self.last_scan_secs;
        tr(
            &format!("{items} em {groups} · {scan} {when}, em {secs} s"),
            &format!("{items} in {groups} · {scan} {when}, in {secs} s"),
            &format!("{items} en {groups} · {scan} {when}, en {secs} s"),
        )
    }

    /// One card per kind of item, then one per scan group, two to a row, on the same scale.
    fn category_cards(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let groups: Vec<(ScanGroup, GroupState)> = ScanGroup::SHOWN
            .into_iter()
            .map(|g| (g, self.group_state(g)))
            // People who don't write code never see a branches card.
            .filter(|(g, state)| {
                *g != ScanGroup::Branches
                    || !matches!(state, GroupState::NotScanned | GroupState::Unavailable)
            })
            .collect();
        let group_sizes = groups.iter().map(|(_, state)| match state {
            GroupState::Found { size, .. } => *size,
            _ => 0,
        });
        let scale = CATEGORIES
            .iter()
            .map(|c| self.total_in(*c))
            .chain(group_sizes)
            .max()
            .unwrap_or(0);
        let mut grid = div().grid().grid_cols(2).gap(px(space::M));
        for category in CATEGORIES {
            grid = grid.child(self.category_card(category, scale, theme, cx));
        }
        for (group, state) in groups {
            grid = grid.child(self.group_card(group, state, scale, theme, cx));
        }
        grid
    }

    fn group_subtitle(&self, group: ScanGroup) -> String {
        match group {
            ScanGroup::LargeFiles => {
                let min = i18n::bytes(self.large.min_size);
                tr(
                    &format!("Arquivos a partir de {min} na sua pasta pessoal."),
                    &format!("Files of {min} or more in your home folder."),
                    &format!("Archivos desde {min} en tu carpeta personal."),
                )
            }
            ScanGroup::Duplicates => tr(
                "Cópias extras de arquivos iguais na sua pasta pessoal.",
                "Extra copies of identical files in your home folder.",
                "Copias extra de archivos idénticos en tu carpeta personal.",
            ),
            ScanGroup::Branches => tr(
                "Branches que já entraram na principal e worktrees extras.",
                "Branches already merged and extra worktrees.",
                "Ramas ya fusionadas y worktrees extra.",
            ),
        }
    }

    /// The big value and the note beside it on a group's card.
    fn group_amount(&self, group: ScanGroup, state: GroupState) -> (String, Option<String>) {
        match state {
            GroupState::NotScanned | GroupState::Unavailable => (
                tr("Não analisado", "Not scanned", "No analizado"),
                Some(tr(
                    "Entra na análise completa",
                    "Part of the full scan",
                    "Entra en el análisis completo",
                )),
            ),
            GroupState::Waiting => (tr("Na fila", "Up next", "En cola"), None),
            GroupState::Running => (tr("Procurando…", "Looking…", "Buscando…"), None),
            GroupState::Failed => (
                tr(
                    "Não deu para ver agora",
                    "Couldn't check right now",
                    "No se pudo revisar ahora",
                ),
                None,
            ),
            GroupState::Nothing => (tr("Nada", "Nothing", "Nada"), None),
            GroupState::Found { size, count } => match group {
                ScanGroup::LargeFiles => (
                    i18n::bytes(size),
                    Some(i18n::count(
                        count,
                        ("arquivo", "arquivos"),
                        ("file", "files"),
                        ("archivo", "archivos"),
                    )),
                ),
                ScanGroup::Duplicates => (
                    i18n::bytes(size),
                    Some(i18n::count(
                        count,
                        ("grupo", "grupos"),
                        ("group", "groups"),
                        ("grupo", "grupos"),
                    )),
                ),
                ScanGroup::Branches => (
                    i18n::count(
                        self.branches.merged_count(),
                        ("branch", "branches"),
                        ("branch", "branches"),
                        ("rama", "ramas"),
                    ),
                    Some(i18n::count(
                        self.branches.worktrees.len(),
                        ("worktree", "worktrees"),
                        ("worktree", "worktrees"),
                        ("worktree", "worktrees"),
                    )),
                ),
            },
        }
    }

    /// A scan group's card. It opens the group's page to review; nothing on it is ever
    /// chosen for cleaning.
    fn group_card(
        &self,
        group: ScanGroup,
        state: GroupState,
        scale: u64,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let title = group.title();
        let tint = group_tint(group, theme);
        let (amount, note) = self.group_amount(group, state);
        let size = match state {
            GroupState::Found { size, .. } => size,
            _ => 0,
        };
        let found = matches!(state, GroupState::Found { .. });
        let lit = self
            .chart_hover
            .is_some_and(|h| h.slice == Slice::Group(group));
        let review = tr("Revisar", "Review", "Revisar");
        let spoken = match &note {
            Some(note) => format!("{title}, {amount}, {note}"),
            None => format!("{title}, {amount}"),
        };
        // Like a category card's value; quieter while there is no result to show.
        let value = div()
            .flex()
            .items_center()
            .gap(px(space::S))
            .text_size(px(text_size::HEADING))
            .font_weight(FontWeight::SEMIBOLD)
            .when(!found, |d| d.text_color(theme.text_secondary))
            .when(state == GroupState::Running, |d| {
                d.child(kit::spinner(
                    SharedString::from(format!("card-spin-{group:?}")),
                    theme,
                ))
            })
            .child(amount);
        let page = group_page(group);
        kit::panel(theme)
            .id(SharedString::from(format!("card-{group:?}")))
            .focusable()
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(SharedString::from(spoken))
            .aria_description(tr(
                "Abre a página para revisar e escolher",
                "Opens the page to review and choose",
                "Abre la página para revisar y elegir",
            ))
            .p(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .cursor_pointer()
            .shadow_xs()
            .when(lit, |d| d.border_color(tint.opacity(0.6)))
            .hover(move |s| s.border_color(tint.opacity(0.6)))
            .focus_visible(|s| s.border_color(theme.brand))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                this.hover_card(Slice::Group(group), *on, cx)
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.open(page, cx)))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(space::M))
                    .child(kit::icon_tile(group_icon(group), tint, 34.0))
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
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                                    .child(kit::tag(review, tint)),
                            )
                            .child(
                                div()
                                    .h(px(SUBTITLE_LINE * 2.0))
                                    .text_size(px(text_size::CAPTION))
                                    .line_height(px(SUBTITLE_LINE))
                                    .text_color(theme.text_secondary)
                                    .line_clamp(2)
                                    .child(self.group_subtitle(group)),
                            ),
                    ),
            )
            .child(
                div()
                    // As tall as a category card's value, so the rows line up.
                    .min_h(px(text_size::HEADING * 1.25))
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(space::S))
                    .child(value)
                    .children(note.map(|note| {
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .child(note)
                    })),
            )
            .child(kit::share_bar(size, scale, tint, theme))
    }

    fn category_card(
        &self,
        category: Category,
        scale: u64,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let size = self.total_in(category);
        let count = self.items_in(category).count();
        let title = category_title(category);
        let tint = theme.tint(category);
        let lit = self
            .chart_hover
            .is_some_and(|h| h.slice == Slice::Category(category));
        let amount = if size > 0 {
            i18n::bytes(size)
        } else {
            tr("Nada", "Nothing", "Nada")
        };
        let items = (count > 0).then(|| {
            i18n::count(
                count,
                ("item", "itens"),
                ("item", "items"),
                ("elemento", "elementos"),
            )
        });
        let spoken = match &items {
            Some(items) => format!("{title}, {amount}, {items}"),
            None => format!("{title}, {amount}"),
        };
        kit::panel(theme)
            .id(SharedString::from(format!("card-{category:?}")))
            .focusable()
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(SharedString::from(spoken))
            .aria_description(tr(
                "Abre a lista de itens",
                "Opens the item list",
                "Abre la lista de elementos",
            ))
            .p(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .cursor_pointer()
            .shadow_xs()
            .when(lit, |d| d.border_color(tint.opacity(0.6)))
            .hover(move |s| s.border_color(tint.opacity(0.6)))
            .focus_visible(|s| s.border_color(theme.brand))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                this.hover_card(Slice::Category(category), *on, cx)
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.open(Page::Category(category), cx)))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(space::M))
                    .child(kit::icon_tile(category_icon(category), tint, 34.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(
                                div()
                                    // Two whole lines' room, so the cards in a row line up
                                    // and a long line ends in "…" instead of being cut.
                                    .h(px(SUBTITLE_LINE * 2.0))
                                    .text_size(px(text_size::CAPTION))
                                    .line_height(px(SUBTITLE_LINE))
                                    .text_color(theme.text_secondary)
                                    .line_clamp(2)
                                    .child(category_subtitle(category)),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(space::S))
                    .child(
                        div()
                            .text_size(px(text_size::HEADING))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if size > 0 {
                                theme.text
                            } else {
                                theme.text_secondary
                            })
                            .child(amount),
                    )
                    .children(items.map(|items| {
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .child(items)
                    })),
            )
            .child(kit::share_bar(size, scale, tint, theme))
    }
}

/// Under the big total: how much of it is cleanup, which the category pages clean, and how
/// much the scan groups found, which is never chosen by itself. The markers match the chart:
/// solid for cleanup, a ring for what needs a look.
fn freeable_split(freeable: &Freeable, theme: &Theme) -> impl IntoElement {
    let cleanup = i18n::bytes(freeable.cleanup);
    let review = i18n::bytes(freeable.review());
    let cleanup = tr(
        &format!("{cleanup} de limpeza"),
        &format!("{cleanup} of cleanup"),
        &format!("{cleanup} de limpieza"),
    );
    let review = tr(
        &format!("{review} para revisar"),
        &format!("{review} to review"),
        &format!("{review} para revisar"),
    );
    let part = |marker: Div, text: String| {
        div()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .child(marker.size(px(8.0)).flex_none().rounded_full())
            .child(text)
    };
    div()
        .id("freeable-split")
        .role(Role::Group)
        .aria_label(SharedString::from(format!("{cleanup}, {review}")))
        .aria_description(tr(
            "Arquivos grandes e duplicados não entram em nenhuma limpeza sozinhos: você escolhe na página de cada um.",
            "Large files and duplicates never join a cleanup by themselves: you pick them on their pages.",
            "Los archivos grandes y los duplicados nunca entran solos en una limpieza: los eliges en su página.",
        ))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(space::L))
        .gap_y(px(space::XS))
        .text_size(px(text_size::CALLOUT))
        .font_weight(FontWeight::MEDIUM)
        .child(part(div().bg(theme.brand), cleanup))
        .child(part(
            div().border_2().border_color(theme.text_secondary),
            review,
        ))
}

/// Under the big total: what the scan found that only an administrator can remove, so it
/// is left out of the total.
fn needs_admin_line(size: u64, theme: &Theme) -> impl IntoElement {
    let size = i18n::bytes(size);
    div()
        .id("needs-admin")
        .flex()
        .items_center()
        .gap(px(space::XS))
        .text_size(px(text_size::CAPTION))
        .text_color(theme.text_secondary)
        .child(icon(Icon::Lock, 12.0, theme.text_tertiary))
        .child(tr(
            &format!("Mais {size} pedem administrador e ficam fora desse total."),
            &format!("Another {size} needs an administrator, so it is left out of this total."),
            &format!("Otros {size} necesitan administrador y quedan fuera de este total."),
        ))
}

/// A scan group's color, on its card and on the chart.
pub(super) fn group_tint(group: ScanGroup, theme: &Theme) -> gpui::Hsla {
    match group {
        ScanGroup::LargeFiles => theme.brand,
        ScanGroup::Duplicates => theme.tint(Category::Ai),
        ScanGroup::Branches => theme.tint(Category::Developer),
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
