//! What is drawn over the pages: update banner, toast, the cleanup confirmations,
//! and a title bar for desktops that leave window frames to the app (GNOME on Wayland).

use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, IntoElement, MouseButton, ResizeEdge, Role,
    SharedString, Window, deferred, div, prelude::*, px,
};

use allclean_engine::programs::{ProgramKind, ProgramScope};

use crate::app::{Confirm, Root, file_manager, trash_name};
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};

const TITLE_BAR_HEIGHT: f32 = 36.0;
const EDGE: f32 = 6.0;

impl Root {
    pub(super) fn update_banner(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let release = self.available_release()?;
        if self.update_dismissed {
            return None;
        }
        Some(
            div()
                .id("update-banner")
                .role(Role::Banner)
                .px(px(space::XL))
                .py(px(space::S))
                .flex()
                .items_center()
                .gap(px(space::M))
                .bg(theme.brand_ice)
                .border_b_1()
                .border_color(theme.brand_light.opacity(0.6))
                .child(kit::icon(Icon::ArrowDownCircle, 16.0, theme.brand))
                .child(div().flex_1().child(tr(
                    &format!("O AllClean {} já saiu.", release.version),
                    &format!("AllClean {} is out.", release.version),
                    &format!("AllClean {} ya está disponible.", release.version),
                )))
                .child(
                    kit::button(
                        "banner-download",
                        tr(
                            "Baixar no GitHub",
                            "Download on GitHub",
                            "Descargar en GitHub",
                        ),
                        Kind::Primary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.open_release(cx))),
                )
                .child(
                    kit::icon_button(
                        "banner-close",
                        Icon::X,
                        tr("Fechar aviso", "Close notice", "Cerrar aviso"),
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_dismissed = true;
                        cx.notify();
                    })),
                )
                .into_any_element(),
        )
    }

    pub(super) fn toast_view(&self, theme: &Theme) -> Option<AnyElement> {
        let message = self.toast.clone()?;
        Some(
            deferred(
                div()
                    .absolute()
                    .bottom(px(96.0))
                    .left(px(crate::ui::SIDEBAR_WIDTH))
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        kit::floating(theme)
                            .id("toast")
                            .role(Role::Status)
                            .aria_label(SharedString::from(message.clone()))
                            .max_w(px(520.0))
                            .px(px(space::L))
                            .py(px(space::M))
                            .text_size(px(text_size::CALLOUT))
                            .child(message),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    pub(super) fn confirm_view(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let question = match self.confirm? {
            Confirm::PermanentMode => permanent_mode_question(),
            Confirm::EmptyTrashes => self.empty_trashes_question(),
            Confirm::Worktrees => self.worktrees_question(),
            Confirm::DeleteBranches => self.delete_branches_question(),
            Confirm::Uninstall => self.uninstall_question()?,
            confirm => self.clean_question(confirm),
        };
        Some(self.dialog(question, theme, cx))
    }

    /// The question before the chosen items go, in the words of the cleanup mode in use.
    fn clean_question(&self, confirm: Confirm) -> Question {
        let plan = self.clean_plan(confirm);
        let (count, size) = (plan.count(), plan.size());
        let size = i18n::bytes(size);
        let files = matches!(confirm, Confirm::LargeFiles | Confirm::Duplicates);
        let what = if files {
            i18n::count(
                count,
                ("arquivo", "arquivos"),
                ("file", "files"),
                ("archivo", "archivos"),
            )
        } else {
            i18n::count(
                count,
                ("item", "itens"),
                ("item", "items"),
                ("elemento", "elementos"),
            )
        };
        let one = count == 1;
        // "The selected item will be…" or "The selected items will be…", in each language.
        let (pt_the, en_the, es_the) = match (files, one) {
            (true, true) => (
                "O arquivo selecionado",
                "The selected file",
                "El archivo seleccionado",
            ),
            (true, false) => (
                "Os arquivos selecionados",
                "The selected files",
                "Los archivos seleccionados",
            ),
            (false, true) => (
                "O item selecionado",
                "The selected item",
                "El elemento seleccionado",
            ),
            (false, false) => (
                "Os itens selecionados",
                "The selected items",
                "Los elementos seleccionados",
            ),
        };
        let pick = |single: &'static str, plural: &'static str| if one { single } else { plural };
        let (pt_deleted, es_deleted) = (
            pick("será apagado", "serão apagados"),
            pick("se borrará", "se borrarán"),
        );
        let (pt_moved, es_moved) = (
            pick("será movido", "serão movidos"),
            pick("se moverá", "se moverán"),
        );
        let (pt_it, en_it, es_it) = (
            pick("restaurá-lo", "restaurá-los"),
            pick("it", "them"),
            pick("restaurarlo", "restaurarlos"),
        );
        // Said again here because removing a copy must never feel like losing the file.
        let one_stays = if confirm == Confirm::Duplicates {
            tr(
                " Uma cópia de cada grupo sempre fica.",
                " One copy of each group always stays.",
                " Una copia de cada grupo siempre se queda.",
            )
        } else {
            String::new()
        };
        if self.settings.cleanup_mode.is_permanent() {
            return Question {
                title: tr(
                    &format!("Apagar {what} para sempre?"),
                    &format!("Delete {what} forever?"),
                    &format!("¿Borrar {what} para siempre?"),
                ),
                message: tr(
                    &format!(
                        "{pt_the} {pt_deleted} agora, sem passar pela Lixeira. Isso não pode ser desfeito."
                    ),
                    &format!(
                        "{en_the} will be deleted now, without going to the {}. This can't be undone.",
                        trash_name()
                    ),
                    &format!(
                        "{es_the} {es_deleted} ahora, sin pasar por la {}. Esto no se puede deshacer.",
                        trash_name()
                    ),
                ) + &one_stays,
                action: tr(
                    &format!("Apagar {size} para sempre"),
                    &format!("Delete {size} forever"),
                    &format!("Borrar {size} para siempre"),
                ),
                permanent: true,
            };
        }
        let freed_later = tr(
            " O espaço em disco só é liberado ao esvaziar a Lixeira.",
            &format!(
                " Disk space is freed only when the {} is emptied.",
                trash_name()
            ),
            &format!(
                " El espacio en disco solo se libera al vaciar la {}.",
                trash_name()
            ),
        );
        Question {
            title: tr(
                &format!("Mover {what} à Lixeira?"),
                &format!("Move {what} to the {}?", trash_name()),
                &format!("¿Mover {what} a la {}?", trash_name()),
            ),
            message: tr(
                &format!(
                    "{pt_the} {pt_moved} à Lixeira. Você pode {pt_it} pelo {}.",
                    file_manager()
                ),
                &format!(
                    "{en_the} will be moved to the {}. You can restore {en_it} from the {}.",
                    trash_name(),
                    file_manager()
                ),
                &format!(
                    "{es_the} {es_moved} a la {}. Puedes {es_it} desde el {}.",
                    trash_name(),
                    file_manager()
                ),
            ) + &freed_later
                + &one_stays,
            action: tr(
                &format!("Mover {size} à Lixeira"),
                &format!("Move {size} to the {}", trash_name()),
                &format!("Mover {size} a la {}", trash_name()),
            ),
            permanent: false,
        }
    }

    /// Before a program goes: who removes it, and whether the system will ask for a password.
    fn uninstall_question(&self) -> Option<Question> {
        let program = self.uninstaller.open.as_ref()?;
        let name = program.name.clone();
        let admin = program.scope == ProgramScope::System;
        let question = match (program.kind, program.removal) {
            (ProgramKind::AppImage, _) => {
                let permanent = self.settings.cleanup_mode.is_permanent();
                Question {
                    title: tr(
                        &format!("Desinstalar {name}?"),
                        &format!("Uninstall {name}?"),
                        &format!("¿Desinstalar {name}?"),
                    ),
                    message: if permanent {
                        tr(
                            "O arquivo do app e o atalho dele vão ser apagados para sempre. Isso não pode ser desfeito.",
                            "The app's file and its launcher will be deleted forever. This can't be undone.",
                            "El archivo de la app y su acceso directo se borrarán para siempre. Esto no se puede deshacer.",
                        )
                    } else {
                        tr(
                            "O arquivo do app e o atalho dele vão para a Lixeira.",
                            &format!(
                                "The app's file and its launcher will be moved to the {}.",
                                trash_name()
                            ),
                            &format!(
                                "El archivo de la app y su acceso directo irán a la {}.",
                                trash_name()
                            ),
                        )
                    },
                    action: if permanent {
                        tr(
                            "Apagar para sempre",
                            "Delete forever",
                            "Borrar para siempre",
                        )
                    } else {
                        tr(
                            "Mover à Lixeira",
                            &format!("Move to the {}", trash_name()),
                            &format!("Mover a la {}", trash_name()),
                        )
                    },
                    permanent,
                }
            }
            (ProgramKind::Windows, _) => Question {
                title: tr(
                    &format!("Desinstalar {name}?"),
                    &format!("Uninstall {name}?"),
                    &format!("¿Desinstalar {name}?"),
                ),
                message: tr(
                    "O desinstalador do próprio app vai abrir. Siga os passos dele. Quando ele fechar, o AllClean procura o que sobrou.",
                    "The app's own uninstaller will open. Follow its steps. When it closes, AllClean looks for what was left behind.",
                    "Se abrirá el desinstalador de la propia app. Sigue sus pasos. Cuando se cierre, AllClean busca lo que quedó.",
                ) + &if admin {
                    tr(
                        " O Windows pode pedir permissão de administrador.",
                        " Windows may ask for administrator permission.",
                        " Windows puede pedir permiso de administrador.",
                    )
                } else {
                    String::new()
                },
                action: tr(
                    "Abrir o desinstalador",
                    "Open the uninstaller",
                    "Abrir el desinstalador",
                ),
                permanent: false,
            },
            _ => Question {
                title: tr(
                    &format!("Desinstalar {name}?"),
                    &format!("Uninstall {name}?"),
                    &format!("¿Desinstalar {name}?"),
                ),
                message: tr(
                    "O app vai ser removido do sistema. Depois o AllClean procura o que sobrou.",
                    "The app will be removed from the system. Then AllClean looks for what was left behind.",
                    "La app se quitará del sistema. Después AllClean busca lo que quedó.",
                ) + &if admin {
                    tr(
                        " O sistema pode pedir sua senha.",
                        " The system may ask for your password.",
                        " El sistema puede pedir tu contraseña.",
                    )
                } else {
                    String::new()
                },
                action: tr("Desinstalar", "Uninstall", "Desinstalar"),
                permanent: false,
            },
        };
        Some(question)
    }

    /// Emptying deletes for good, so the question says so plainly and wears the warning color.
    fn empty_trashes_question(&self) -> Question {
        let (bins, items, size) = self.trashes.chosen_total();
        let size = i18n::bytes(size);
        let things = i18n::count(
            items as usize,
            ("item", "itens"),
            ("item", "items"),
            ("elemento", "elementos"),
        );
        let one = bins == 1;
        let name = self
            .trashes
            .chosen()
            .next()
            .map(|b| b.name.clone())
            .unwrap_or_default();
        Question {
            title: if one {
                tr(
                    &format!("Esvaziar {name}?"),
                    &format!("Empty {name}?"),
                    &format!("¿Vaciar {name}?"),
                )
            } else {
                tr(
                    &format!("Esvaziar {bins} lixeiras?"),
                    &format!("Empty {bins} trash bins?"),
                    &format!("¿Vaciar {bins} papeleras?"),
                )
            },
            message: tr(
                &format!(
                    "{things} {} para sempre. Depois de esvaziar, não dá para recuperar nada.",
                    if items == 1 {
                        "será apagado"
                    } else {
                        "serão apagados"
                    }
                ),
                &format!(
                    "{things} will be deleted forever. Once emptied, nothing can be recovered."
                ),
                &format!(
                    "{things} {} para siempre. Después de vaciar, no se puede recuperar nada.",
                    if items == 1 {
                        "se borrará"
                    } else {
                        "se borrarán"
                    }
                ),
            ),
            action: tr(
                &format!("Apagar {size} para sempre"),
                &format!("Delete {size} forever"),
                &format!("Borrar {size} para siempre"),
            ),
            permanent: true,
        }
    }

    /// A question over the whole window. Cancel holds the focus, so Enter never deletes.
    fn dialog(&self, question: Question, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, tint) = if question.permanent {
            (Icon::Alert, theme.danger)
        } else {
            (Icon::Trash, theme.brand)
        };
        let scrim = theme.window.opacity(0.7);
        deferred(
            div()
                .id("confirm-scrim")
                .absolute()
                .inset_0()
                .occlude()
                .bg(scrim)
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(|this, _, window, cx| this.dismiss_confirm(window, cx)))
                .child(
                    kit::floating(theme)
                        .id("confirm-dialog")
                        .role(Role::AlertDialog)
                        .aria_label(SharedString::from(question.title.clone()))
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .w(px(440.0))
                        .p(px(space::XL))
                        .flex()
                        .flex_col()
                        .gap(px(space::M))
                        .shadow_lg()
                        .child(kit::icon_tile(glyph, tint, 40.0))
                        .child(
                            div()
                                .pt(px(space::XS))
                                .text_size(px(text_size::HEADING))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(question.title),
                        )
                        .child(
                            div()
                                .text_size(px(text_size::BODY))
                                .text_color(theme.text_secondary)
                                .child(question.message),
                        )
                        .child(
                            div()
                                .pt(px(space::M))
                                .flex()
                                .justify_end()
                                .gap(px(space::S))
                                .child(
                                    kit::button(
                                        "confirm-cancel",
                                        tr("Cancelar", "Cancel", "Cancelar"),
                                        Kind::Secondary,
                                        true,
                                        theme,
                                    )
                                    .track_focus(&self.dialog_focus)
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.dismiss_confirm(window, cx),
                                    )),
                                )
                                .child(
                                    kit::button(
                                        "confirm-accept",
                                        question.action,
                                        // Red only for what can't be undone, like the action bar.
                                        if question.permanent {
                                            Kind::Danger
                                        } else {
                                            Kind::Primary
                                        },
                                        true,
                                        theme,
                                    )
                                    .track_focus(&self.dialog_accept)
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.accept_confirm(window, cx),
                                    )),
                                ),
                        ),
                ),
        )
        .with_priority(2)
        .into_any_element()
    }
}

/// What a confirmation asks, says and offers.
pub(super) struct Question {
    pub title: String,
    pub message: String,
    pub action: String,
    /// Nothing can be undone: the dialog wears the warning color.
    pub permanent: bool,
}

/// Asked once each time "Delete forever" is chosen in Settings.
fn permanent_mode_question() -> Question {
    Question {
        title: tr(
            "Apagar para sempre ao limpar?",
            "Delete forever when cleaning?",
            "¿Borrar para siempre al limpiar?",
        ),
        message: tr(
            "Com isso ligado, o que você limpar não passa pela Lixeira e não dá para recuperar. O AllClean continua perguntando antes de cada limpeza, e o que está em Nunca apagar continua protegido.",
            &format!(
                "With this on, what you clean skips the {} and can't be recovered. AllClean still asks before every cleanup, and anything in Never delete stays protected.",
                trash_name()
            ),
            &format!(
                "Con esto activado, lo que limpies no pasa por la {} y no se puede recuperar. AllClean sigue preguntando antes de cada limpieza, y lo que está en Nunca borrar sigue protegido.",
                trash_name()
            ),
        ),
        action: tr(
            "Apagar para sempre",
            "Delete forever",
            "Borrar para siempre",
        ),
        permanent: true,
    }
}

/// Drag area and window buttons, only where the desktop draws no frame.
pub(super) fn title_bar(theme: &Theme, window: &Window) -> impl IntoElement {
    let maximized = window.is_maximized();
    let control = |id: &'static str, glyph: Icon, label: String| {
        let hover = theme.fill;
        div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .role(Role::Button)
            .aria_label(label)
            .size(px(TITLE_BAR_HEIGHT - space::S))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::CONTROL))
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|s| s.border_color(theme.brand))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .child(kit::icon(glyph, 14.0, theme.text_secondary))
    };
    div()
        .id("title-bar")
        .h(px(TITLE_BAR_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(space::XS))
        .px(px(space::S))
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count >= 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .child(
            control(
                "win-min",
                Icon::Minus,
                tr("Minimizar", "Minimize", "Minimizar"),
            )
            .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            control(
                "win-max",
                Icon::Square,
                if maximized {
                    tr("Restaurar", "Restore", "Restaurar")
                } else {
                    tr("Maximizar", "Maximize", "Maximizar")
                },
            )
            .on_click(|_, window, _| window.zoom_window()),
        )
        .child(
            control("win-close", Icon::X, tr("Fechar", "Close", "Cerrar"))
                .on_click(|_, window, _| window.remove_window()),
        )
}

/// Invisible strips on the window edges for resizing when the app draws the frame.
pub(super) fn resize_edges() -> Vec<AnyElement> {
    let edges = [
        (ResizeEdge::Top, CursorStyle::ResizeUpDown),
        (ResizeEdge::Bottom, CursorStyle::ResizeUpDown),
        (ResizeEdge::Left, CursorStyle::ResizeLeftRight),
        (ResizeEdge::Right, CursorStyle::ResizeLeftRight),
        (ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight),
    ];
    edges
        .into_iter()
        .map(|(edge, cursor)| {
            let strip = div().absolute().cursor(cursor).on_mouse_down(
                MouseButton::Left,
                move |_, window, cx| {
                    cx.stop_propagation();
                    window.start_window_resize(edge);
                },
            );
            let strip = match edge {
                ResizeEdge::Top => strip.top_0().left_0().right_0().h(px(EDGE)),
                ResizeEdge::Bottom => strip.bottom_0().left_0().right_0().h(px(EDGE)),
                ResizeEdge::Left => strip.top_0().bottom_0().left_0().w(px(EDGE)),
                ResizeEdge::Right => strip.top_0().bottom_0().right_0().w(px(EDGE)),
                _ => strip.bottom_0().right_0().size(px(EDGE * 2.0)),
            };
            strip.into_any_element()
        })
        .collect()
}
