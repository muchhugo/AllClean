//! Uninstall apps: the programs on this computer, and one program's page where it is
//! removed the way it was installed and what it left behind is offered.

use allclean_engine::Category;
use allclean_engine::programs::{
    LeftoverPlace, Program, ProgramKind, ProgramLeftover, ProgramScope, Removal,
};
use gpui::{AnyElement, Context, FontWeight, IntoElement, SharedString, div, img, prelude::*, px};

use crate::app::{Confirm, Phase, Root, uninstaller_title};
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::tools::uninstaller::{Step, WINDOWS_APPS_PAGE};
use crate::ui::category::{BAR_ROOM, ROW_HEIGHT, SIZE_COLUMN, floating_bar};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

const LIST_ICON: f32 = 32.0;
const PAGE_ICON: f32 = 44.0;
/// Width of the search field above the list.
const SEARCH_WIDTH: f32 = 260.0;

impl Root {
    pub(super) fn uninstaller_page(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        match self.uninstaller.open.clone() {
            Some(program) => self.program_page(&program, theme, cx).into_any_element(),
            None => self.programs_list_page(theme, cx).into_any_element(),
        }
    }

    fn programs_list_page(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .child(
                kit::page_header(
                    Icon::Package,
                    theme.tint(Category::Orphans),
                    uninstaller_title(),
                    tr(
                        "Remove um app com o desinstalador dele e depois procura o que ficou para trás.",
                        "Removes an app with its own uninstaller, then looks for what it left behind.",
                        "Quita una app con su propio desinstalador y después busca lo que dejó.",
                    ),
                    theme,
                )
                .child(
                    kit::controls_row()
                        .child(div().w(px(SEARCH_WIDTH)).child(self.search.clone()))
                        .child(div().flex_1())
                        .child(
                            kit::button_with_icon(
                                "programs-refresh",
                                Icon::RotateCw,
                                tr("Atualizar", "Refresh", "Actualizar"),
                                Kind::Secondary,
                                true,
                                theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.load_programs(cx))),
                        ),
                ),
            );

        let query = self.search.read(cx).text().to_string();
        let visible = self.uninstaller.visible(&query);
        let listed = self.uninstaller.phase == Phase::Loaded
            && self.uninstaller.supported
            && !self.uninstaller.programs.is_empty();
        let body = if listed && !visible.is_empty() {
            let mut list = div()
                .id("programs-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(space::XL))
                .flex()
                .flex_col();
            for program in visible {
                list = list.child(self.program_row(program, theme, cx));
            }
            list.into_any_element()
        } else if listed {
            kit::state_message(theme)
                .child(kit::state_icon(Icon::Search, theme.text_secondary))
                .child(kit::state_title(
                    tr(
                        "Nenhum app com esse nome",
                        "No app with that name",
                        "Ninguna app con ese nombre",
                    ),
                    theme,
                ))
                .into_any_element()
        } else {
            self.programs_state(theme, cx).into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(kit::divider(theme))
            .child(body)
    }

    fn programs_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let message = kit::state_message(theme);
        match self.uninstaller.phase {
            Phase::Idle | Phase::Loading => message
                .child(kit::spinner("programs-spinner", theme))
                .child(kit::state_title(
                    tr(
                        "Vendo os apps instalados…",
                        "Looking at the installed apps…",
                        "Revisando las apps instaladas…",
                    ),
                    theme,
                )),
            Phase::Failed => message
                .child(kit::state_icon(Icon::Alert, theme.warning))
                .child(kit::state_title(
                    tr(
                        "Não deu para ler os apps instalados.",
                        "The installed apps couldn't be read.",
                        "No se pudieron leer las apps instaladas.",
                    ),
                    theme,
                ))
                .child(kit::state_action(
                    kit::button(
                        "retry-programs",
                        tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.load_programs(cx))),
                )),
            Phase::Loaded if !self.uninstaller.supported => message
                .child(kit::state_icon(Icon::Package, theme.text_secondary))
                .child(kit::state_title(
                    tr(
                        "Este sistema não mostra os apps instalados.",
                        "This system doesn't show its installed apps.",
                        "Este sistema no muestra sus apps instaladas.",
                    ),
                    theme,
                )),
            Phase::Loaded => message
                .child(kit::state_icon(Icon::Package, theme.text_secondary))
                .child(kit::state_title(
                    tr(
                        "Nenhum app para desinstalar",
                        "No apps to uninstall",
                        "Ninguna app para desinstalar",
                    ),
                    theme,
                )),
        }
    }

    fn program_row(
        &self,
        program: &Program,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let hover = theme.text.opacity(0.035);
        let id = program.id.clone();
        div()
            .id(SharedString::from(format!("program:{}", program.id)))
            .role(gpui::Role::Button)
            .aria_label(SharedString::from(program.name.clone()))
            .w_full()
            .h(px(ROW_HEIGHT + space::S))
            .flex_none()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .on_click(cx.listener(move |this, _, _, cx| this.open_program(&id, cx)))
            .child(self.program_icon(program, LIST_ICON, theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(program.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(text_size::CAPTION))
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(program_detail(program)),
                    ),
            )
            .child(size_cell(program.size))
            .child(kit::icon(Icon::ChevronRight, 14.0, theme.text_tertiary))
    }

    /// The program's picture, or a generic package tile.
    fn program_icon(&self, program: &Program, size: f32, theme: &Theme) -> AnyElement {
        let tint = theme.tint(Category::Orphans);
        let generic = move || kit::icon_tile(Icon::Package, tint, size).into_any_element();
        match program
            .icon
            .as_deref()
            .and_then(|path| self.app_icons.get(path))
        {
            Some(source) => img(source)
                .size(px(size))
                .flex_none()
                .rounded(px(radius::CONTROL - 2.0))
                .with_fallback(generic)
                .into_any_element(),
            None => generic(),
        }
    }

    fn program_page(
        &self,
        program: &Program,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy = self.uninstaller.busy();
        let header = div()
            .px(px(space::XL))
            .pt(px(space::L))
            .pb(px(space::M))
            .flex()
            .flex_col()
            .gap(px(space::L))
            .child(
                div().flex().child(
                    kit::button(
                        "program-back",
                        tr("Voltar à lista", "Back to the list", "Volver a la lista"),
                        Kind::Secondary,
                        !busy,
                        theme,
                    )
                    .when(!busy, |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.close_program(cx)))
                    }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(space::M))
                    .child(self.program_icon(program, PAGE_ICON, theme))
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
                                    .role(gpui::Role::Heading)
                                    .aria_label(SharedString::from(program.name.clone()))
                                    .text_size(px(text_size::HEADING + 2.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(program.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(text_size::CALLOUT))
                                    .text_color(theme.text_secondary)
                                    .child(program_detail(program)),
                            )
                            .children(program.location.clone().map(|location| {
                                div()
                                    .font_family(theme.mono.clone())
                                    .text_size(px(text_size::CAPTION))
                                    .text_color(theme.text_secondary)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis_middle()
                                    .child(location)
                            })),
                    )
                    .child(size_cell(program.size)),
            );

        let leftovers = self.uninstaller.step == Step::Leftovers;
        let body = div()
            .id("program-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(px(if leftovers { BAR_ROOM } else { space::XL }))
            .flex()
            .flex_col()
            .child(self.program_step(program, theme, cx))
            .when(leftovers, |d| {
                d.child(self.leftovers_list(program, theme, cx))
            });

        div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .child(header)
            .child(kit::divider(theme))
            .child(body)
            .children(leftovers.then(|| self.leftovers_bar(theme, cx)))
    }

    /// What can be done now, and what happened last.
    fn program_step(
        &self,
        program: &Program,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let name = program.name.clone();
        let panel = div()
            .px(px(space::XL))
            .pt(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M));
        match &self.uninstaller.step {
            Step::Ready => panel
                .child(kit::footnote(removal_note(program), theme))
                .child(
                    div()
                        .flex()
                        .gap(px(space::S))
                        .child(self.uninstall_button(program, Kind::Primary, theme, cx)),
                ),
            Step::Removing => panel.child(busy_line(
                "program-removing",
                tr(
                    "Esperando o desinstalador terminar…",
                    "Waiting for the uninstaller to finish…",
                    "Esperando a que termine el desinstalador…",
                ),
                theme,
            )),
            Step::Searching => panel.child(busy_line(
                "program-searching",
                tr(
                    "Procurando o que ficou para trás…",
                    "Looking for what was left behind…",
                    "Buscando lo que quedó…",
                ),
                theme,
            )),
            Step::Elsewhere { command } => {
                let message = match command {
                    Some(_) => tr(
                        "Rode este comando num terminal. Ele pede sua senha e mostra o que mais vai sair antes de você confirmar. Depois, volte aqui e procure os restos.",
                        "Run this command in a terminal. It asks for your password and shows what else would go before you confirm. Then come back and look for leftovers.",
                        "Ejecuta este comando en una terminal. Pide tu contraseña y muestra qué más se quitaría antes de confirmar. Después, vuelve y busca los restos.",
                    ),
                    None => tr(
                        &format!("Desinstale {name} pelos Ajustes do Windows. Depois, volte aqui e procure os restos."),
                        &format!("Uninstall {name} from Windows Settings. Then come back and look for leftovers."),
                        &format!("Desinstala {name} desde la Configuración de Windows. Después, vuelve y busca los restos."),
                    ),
                };
                panel
                    .child(div().child(message))
                    .children(command.as_deref().map(|c| self.command_box(c, theme, cx)))
                    .child(self.after_buttons(program, command.is_none(), theme, cx))
            }
            Step::StillInstalled => panel
                .child(div().child(if program.kind == ProgramKind::Windows {
                    tr(
                        &format!("{name} ainda está instalado. Se o desinstalador continua aberto, termine por lá e depois procure os restos."),
                        &format!("{name} is still installed. If its uninstaller is still open, finish there and then look for leftovers."),
                        &format!("{name} sigue instalado. Si su desinstalador sigue abierto, termina ahí y después busca los restos."),
                    )
                } else {
                    tr(
                        &format!("{name} ainda está instalado. Termine a remoção e depois procure os restos."),
                        &format!("{name} is still installed. Finish removing it and then look for leftovers."),
                        &format!("{name} sigue instalado. Termina de quitarlo y después busca los restos."),
                    )
                }))
                .child(self.after_buttons(program, true, theme, cx)),
            Step::Cancelled => panel
                .child(div().child(tr(
                    "Nada foi removido: a permissão de administrador não foi dada.",
                    "Nothing was removed: administrator permission wasn't given.",
                    "No se quitó nada: no se dio el permiso de administrador.",
                )))
                .child(self.after_buttons(program, true, theme, cx)),
            Step::Failed { command } => panel
                .child(div().text_color(theme.warning).child(tr(
                    &format!("Não deu para desinstalar {name} daqui."),
                    &format!("{name} couldn't be uninstalled from here."),
                    &format!("No se pudo desinstalar {name} desde aquí."),
                )))
                .children(command.as_deref().map(|c| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(space::S))
                        .child(kit::footnote(
                            tr(
                                "Dá para fazer o mesmo num terminal:",
                                "The same can be done in a terminal:",
                                "Se puede hacer lo mismo en una terminal:",
                            ),
                            theme,
                        ))
                        .child(self.command_box(c, theme, cx))
                }))
                .child(self.after_buttons(program, true, theme, cx)),
            Step::Leftovers => panel.child(self.leftovers_heading(program, theme)),
        }
    }

    fn uninstall_button(
        &self,
        program: &Program,
        kind: Kind,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = match program.removal {
            Removal::Settings => tr(
                "Desinstalar pelo Windows",
                "Uninstall in Windows",
                "Desinstalar con Windows",
            ),
            Removal::Terminal => tr(
                "Mostrar o comando",
                "Show the command",
                "Mostrar el comando",
            ),
            Removal::Uninstaller | Removal::Files => {
                tr("Desinstalar…", "Uninstall…", "Desinstalar…")
            }
        };
        let enabled = !self.uninstaller.busy() && !self.trashing;
        kit::button_with_icon(
            "program-uninstall",
            Icon::Trash,
            label,
            kind,
            enabled,
            theme,
        )
        .when(enabled, |b| {
            b.on_click(cx.listener(|this, _, window, cx| this.start_uninstall(window, cx)))
        })
    }

    /// "Look for leftovers", and the way to try removing again.
    fn after_buttons(
        &self,
        program: &Program,
        again: bool,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let enabled = !self.uninstaller.busy();
        let reopen_settings = program.removal == Removal::Settings;
        div()
            .flex()
            .flex_wrap()
            .gap(px(space::S))
            .child(
                kit::button_with_icon(
                    "program-search",
                    Icon::Search,
                    tr("Procurar restos", "Look for leftovers", "Buscar restos"),
                    Kind::Primary,
                    enabled,
                    theme,
                )
                .when(enabled, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.search_leftovers(cx)))
                }),
            )
            .when(again && !reopen_settings, |d| {
                d.child(self.uninstall_button(program, Kind::Secondary, theme, cx))
            })
            .when(reopen_settings, |d| {
                d.child(
                    kit::button(
                        "program-settings",
                        tr(
                            "Abrir os Ajustes do Windows",
                            "Open Windows Settings",
                            "Abrir la Configuración de Windows",
                        ),
                        Kind::Secondary,
                        enabled,
                        theme,
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.open_url(WINDOWS_APPS_PAGE))),
                )
            })
    }

    /// A command to type, in the fixed-width font, with a button that copies it.
    fn command_box(
        &self,
        command: &str,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let copied = command.to_string();
        div()
            .flex()
            .items_center()
            .gap(px(space::S))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(space::M))
                    .py(px(space::S))
                    .rounded(px(radius::CONTROL))
                    .bg(theme.fill)
                    .font_family(theme.mono.clone())
                    .text_size(px(text_size::CALLOUT))
                    .child(command.to_string()),
            )
            .child(
                kit::button_with_icon(
                    "copy-command",
                    Icon::Copy,
                    tr("Copiar", "Copy", "Copiar"),
                    Kind::Secondary,
                    true,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.copy_command(&copied, cx))),
            )
    }

    fn leftovers_heading(&self, program: &Program, theme: &Theme) -> impl IntoElement {
        let count = self.uninstaller.leftovers.len();
        let title = if count == 0 {
            tr(
                &format!("{} saiu e não deixou nada para trás.", program.name),
                &format!("{} is gone and left nothing behind.", program.name),
                &format!("{} se quitó y no dejó nada.", program.name),
            )
        } else {
            tr(
                &format!("{} saiu. Isto ficou para trás:", program.name),
                &format!("{} is gone. This was left behind:", program.name),
                &format!("{} se quitó. Esto quedó:", program.name),
            )
        };
        let mut notes = Vec::new();
        if self.uninstaller.leftovers.iter().any(|l| !l.sure) {
            notes.push(tr(
                "O que foi achado só pelo nome começa desmarcado. Confira antes de remover.",
                "What was found only by its name starts unticked. Check it before removing.",
                "Lo que se encontró solo por el nombre empieza sin marcar. Revísalo antes de quitarlo.",
            ));
        }
        if program.kind == ProgramKind::Windows {
            notes.push(tr(
                "Entradas do Registro do Windows ficam como estão.",
                "Windows Registry entries are left as they are.",
                "Las entradas del Registro de Windows se quedan como están.",
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(px(space::XS))
            .child(kit::section_label(title, theme))
            .children(notes.into_iter().map(|n| kit::footnote(n, theme)))
    }

    fn leftovers_list(
        &self,
        program: &Program,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut list = div().pt(px(space::S)).flex().flex_col();
        for leftover in &self.uninstaller.leftovers {
            list = list.child(self.leftover_row(program, leftover, theme, cx));
        }
        list
    }

    fn leftover_row(
        &self,
        program: &Program,
        leftover: &ProgramLeftover,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let removable = leftover.removable;
        let checked = removable && self.uninstaller.chosen.contains(&leftover.path);
        let name = std::path::Path::new(&leftover.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| leftover.path.clone());
        let hover = theme.text.opacity(0.035);
        let toggle = leftover.path.clone();
        let check = leftover.path.clone();
        let mut tags = div()
            .flex()
            .items_center()
            .gap(px(space::XS))
            .child(kit::tag(place_label(leftover.place), theme.text_secondary));
        if !leftover.sure {
            tags = tags.child(kit::tag(
                tr(
                    "Achado pelo nome",
                    "Found by name",
                    "Encontrado por el nombre",
                ),
                theme.warning,
            ));
        }
        if !removable {
            tags = tags
                .child(kit::icon(Icon::Lock, 12.0, theme.text_tertiary))
                .child(kit::footnote(
                    tr(
                        "Precisa de administrador",
                        "Needs an administrator",
                        "Necesita administrador",
                    ),
                    theme,
                ));
        }
        div()
            .id(SharedString::from(format!("leftover:{}", leftover.path)))
            .w_full()
            .h(px(ROW_HEIGHT + space::L))
            .flex_none()
            .hover(move |s| s.bg(hover))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::M))
            .when(removable, |row| {
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_leftover_chosen(&toggle, !checked, cx)
                    }))
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("leftover-check:{}", leftover.path)),
                    checked,
                    removable,
                    name.clone(),
                    theme,
                )
                .when(removable, |c| {
                    c.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_leftover_chosen(&check, !checked, cx)
                    }))
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(kit::name_and_path(
                        name.clone(),
                        leftover.path.clone(),
                        theme,
                    ))
                    .child(tags),
            )
            .child(size_cell(leftover.size))
            .child(self.reveal_button(&leftover.path, &program.name, theme, cx))
    }

    fn leftovers_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let plan = self.uninstaller.plan();
        let (count, size) = (plan.count(), plan.size());
        let enabled = count > 0 && !self.trashing;
        let summary = if count == 0 {
            i18n::nothing_selected()
        } else {
            let chosen = i18n::count(
                count,
                ("item escolhido", "itens escolhidos"),
                ("item chosen", "items chosen"),
                ("elemento elegido", "elementos elegidos"),
            );
            format!("{chosen} · {}", i18n::bytes(size))
        };
        floating_bar(
            summary,
            Some(self.cleanup_hint()),
            self.trashing
                .then(|| tr("Limpando…", "Cleaning…", "Limpiando…")),
            kit::button(
                "remove-leftovers",
                tr("Remover restos…", "Remove leftovers…", "Quitar restos…"),
                Kind::Primary,
                enabled,
                theme,
            )
            .when(enabled, |b| {
                b.on_click(cx.listener(|this, _, window, cx| {
                    this.ask_confirm(Confirm::Leftovers, window, cx)
                }))
            })
            .into_any_element(),
            theme,
        )
    }
}

fn busy_line(id: &'static str, text: String, theme: &Theme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(space::S))
        .child(kit::spinner(id, theme))
        .child(text)
}

fn size_cell(size: u64) -> impl IntoElement {
    div()
        .w(px(SIZE_COLUMN))
        .flex_none()
        .flex()
        .justify_end()
        .font_weight(FontWeight::SEMIBOLD)
        // Some installers don't say how big their program is.
        .child(if size > 0 {
            i18n::bytes(size)
        } else {
            String::new()
        })
}

/// How it was installed, its maker and its version, in one line.
fn program_detail(program: &Program) -> String {
    let how = match program.kind {
        ProgramKind::Windows => None,
        ProgramKind::Flatpak if program.scope == ProgramScope::User => Some(tr(
            "Flatpak, só para você",
            "Flatpak, just for you",
            "Flatpak, solo para ti",
        )),
        ProgramKind::Flatpak => Some("Flatpak".to_string()),
        ProgramKind::Snap => Some("Snap".to_string()),
        ProgramKind::AppImage => Some("AppImage".to_string()),
        ProgramKind::Package => Some(tr(
            "Pacote do sistema",
            "System package",
            "Paquete del sistema",
        )),
    };
    let parts: Vec<String> = how
        .into_iter()
        .chain(program.publisher.clone())
        .chain(program.version.clone())
        .collect();
    if parts.is_empty() {
        tr("Programa", "Program", "Programa")
    } else {
        parts.join(" · ")
    }
}

/// What will happen when the person presses the button.
fn removal_note(program: &Program) -> String {
    match program.removal {
        Removal::Uninstaller if program.kind == ProgramKind::Windows => tr(
            "Abre o desinstalador do próprio app. Quando ele fechar, o AllClean procura o que sobrou.",
            "Opens the app's own uninstaller. When it closes, AllClean looks for what was left behind.",
            "Abre el desinstalador de la propia app. Cuando se cierre, AllClean busca lo que quedó.",
        ),
        Removal::Uninstaller => tr(
            "Remove o app do sistema e depois procura o que sobrou.",
            "Removes the app from the system, then looks for what was left behind.",
            "Quita la app del sistema y después busca lo que quedó.",
        ),
        Removal::Files => tr(
            "Remove o arquivo do app e o atalho dele, como qualquer item limpo, e depois procura o que sobrou.",
            "Removes the app's file and its launcher like any cleaned item, then looks for what was left behind.",
            "Quita el archivo de la app y su acceso directo como cualquier elemento limpiado, y después busca lo que quedó.",
        ),
        Removal::Terminal => tr(
            "Apps do gerenciador de pacotes saem por um comando no terminal, com a sua senha. O AllClean mostra o comando certo.",
            "Apps from the package manager are removed with a command in a terminal, with your password. AllClean shows the right command.",
            "Las apps del gestor de paquetes se quitan con un comando en la terminal, con tu contraseña. AllClean muestra el comando correcto.",
        ),
        Removal::Settings => tr(
            "O comando de desinstalação deste app não pode ser aberto com segurança daqui. O Windows remove pelos Ajustes.",
            "This app's uninstall command can't be started safely from here. Windows removes it in Settings.",
            "El comando de desinstalación de esta app no se puede abrir con seguridad desde aquí. Windows la quita en Configuración.",
        ),
    }
}

fn place_label(place: LeftoverPlace) -> String {
    match place {
        LeftoverPlace::InstallFolder => tr(
            "Pasta do programa",
            "Program folder",
            "Carpeta del programa",
        ),
        LeftoverPlace::Settings => tr("Configurações", "Settings", "Configuración"),
        LeftoverPlace::Data => tr("Dados", "Data", "Datos"),
        LeftoverPlace::Cache => tr("Cache", "Cache", "Caché"),
        LeftoverPlace::Shortcut => tr(
            "Atalho no menu Iniciar",
            "Start menu shortcut",
            "Acceso directo del menú Inicio",
        ),
    }
}
