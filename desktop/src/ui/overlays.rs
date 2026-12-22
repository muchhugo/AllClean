//! What is drawn over the pages: update banner, toast, the cleanup confirmations,
//! and a title bar for desktops that leave window frames to the app (GNOME on Wayland).

use allclean_engine::Category;
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, IntoElement, MouseButton, ResizeEdge, Role,
    SharedString, Window, deferred, div, prelude::*, px,
};

use allclean_engine::programs::{ProgramKind, ProgramScope};

use crate::app::{Confirm, Page, Root, category_title, file_manager, trash_name};
use crate::i18n::{self, tr};
use crate::theme::{Theme, radius, space, text_size};
use crate::tools::{admin_clean, failures};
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

    pub(super) fn toast_view(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let message = self.toast.clone()?;
        let buttons = self
            .toast_receipt
            .is_some()
            .then(|| receipt_buttons(theme, cx));
        let details = self.toast_details.then(|| {
            kit::button(
                "toast-details",
                tr("Ver detalhes", "See details", "Ver detalles"),
                Kind::Secondary,
                true,
                theme,
            )
            .flex_none()
            .on_click(cx.listener(|this, _, window, cx| this.open_failures(window, cx)))
        });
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
                            .max_w(px(560.0))
                            .px(px(space::L))
                            .py(px(space::M))
                            .flex()
                            .items_center()
                            .gap(px(space::M))
                            .text_size(px(text_size::CALLOUT))
                            .child(div().flex_1().min_w_0().child(message))
                            .children(details)
                            .children(buttons),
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
            Confirm::TrayNotice => tray_notice(),
            Confirm::AllChosen => self.all_chosen_question(),
            confirm => self.clean_question(confirm),
        };
        Some(self.dialog(question, theme, cx))
    }

    /// The question before the chosen items go, in the words of the cleanup mode in use.
    fn clean_question(&self, confirm: Confirm) -> Question {
        let plan = self.clean_plan(confirm);
        let (count, size) = (plan.count(), plan.size());
        // System items only an administrator can clean go for good, whatever the mode.
        let only_admin = plan.targets.is_empty() && !plan.admin.is_empty();
        let admin_note = if plan.admin.is_empty() {
            String::new()
        } else {
            admin_clean::confirm_note(plan.admin.len(), only_admin)
        };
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
        // History and cookies: say first, browser by browser, what goes with them.
        let losses = if confirm == Confirm::Items && self.page == Page::Category(Category::Privacy)
        {
            self.privacy_losses()
                .into_iter()
                .map(|loss| loss + " ")
                .collect::<String>()
        } else {
            String::new()
        };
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
        if self.settings.cleanup_mode.is_permanent() || only_admin {
            return Question {
                title: tr(
                    &format!("Apagar {what} para sempre?"),
                    &format!("Delete {what} forever?"),
                    &format!("¿Borrar {what} para siempre?"),
                ),
                message: losses.clone()
                    + &tr(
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
                    )
                    + &one_stays
                    + &admin_note,
                action: tr(
                    &format!("Apagar {size} para sempre"),
                    &format!("Delete {size} forever"),
                    &format!("Borrar {size} para siempre"),
                ),
                permanent: true,
                ..Question::default()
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
            message: losses
                + &tr(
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
                )
                + &freed_later
                + &one_stays
                + &admin_note,
            action: tr(
                &format!("Mover {size} à Lixeira"),
                &format!("Move {size} to the {}", trash_name()),
                &format!("Mover {size} a la {}", trash_name()),
            ),
            permanent: !plan.admin.is_empty(),
            ..Question::default()
        }
    }

    /// Everything ticked at once: the usual question, with each category and what it takes,
    /// so the person reviews what goes before it goes.
    fn all_chosen_question(&self) -> Question {
        let details = self
            .chosen_by_category()
            .into_iter()
            .map(|(category, count, size)| {
                let items = i18n::count(
                    count,
                    ("item", "itens"),
                    ("item", "items"),
                    ("elemento", "elementos"),
                );
                (
                    category_title(category),
                    format!("{} · {items}", i18n::bytes(size)),
                )
            })
            .collect();
        Question {
            details,
            ..self.clean_question(Confirm::AllChosen)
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
                    ..Question::default()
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
                ..Question::default()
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
                ..Question::default()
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
            ..Question::default()
        }
    }

    /// A question over the whole window. Cancel holds the focus, so Enter never deletes.
    fn dialog(&self, question: Question, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let (glyph, tint) = if question.permanent {
            (Icon::Alert, theme.danger)
        } else {
            (question.icon.unwrap_or(Icon::Trash), theme.brand)
        };
        let cancel = question
            .cancel
            .unwrap_or_else(|| tr("Cancelar", "Cancel", "Cancelar"));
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
                        .when(!question.details.is_empty(), |d| {
                            d.child(details_list(question.details, theme))
                        })
                        .child(
                            div()
                                .pt(px(space::M))
                                .flex()
                                .justify_end()
                                .gap(px(space::S))
                                .child(
                                    kit::button(
                                        "confirm-cancel",
                                        cancel,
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

impl Root {
    /// The list behind the toast's "See details": each item the last cleanup left, and why.
    pub(super) fn failures_view(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.showing_failures {
            return None;
        }
        let count = self.failures.len();
        let subtitle = if count == 1 {
            tr(
                "1 item continua no lugar.",
                "1 item stayed where it was.",
                "1 elemento sigue en su sitio.",
            )
        } else {
            tr(
                &format!("{count} itens continuam no lugar."),
                &format!("{count} items stayed where they were."),
                &format!("{count} elementos siguen en su sitio."),
            )
        };
        let rows = self.failures.iter().map(|failure| {
            div()
                .py(px(space::S))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(failure.name()),
                )
                .child(
                    div()
                        .text_size(px(text_size::CALLOUT))
                        .text_color(theme.text_secondary)
                        .child(failures::reason_text(failure.reason)),
                )
                .child(
                    div()
                        .text_size(px(text_size::CAPTION))
                        .text_color(theme.text_tertiary)
                        .truncate()
                        .child(crate::settings::tilde(std::path::Path::new(&failure.path))),
                )
        });
        let title = tr("O que não saiu", "What didn't go", "Lo que no se fue");
        Some(
            deferred(
                div()
                    .id("failures-scrim")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(theme.window.opacity(0.7))
                    .flex()
                    .items_center()
                    .justify_center()
                    .on_click(cx.listener(|this, _, window, cx| this.close_failures(window, cx)))
                    .child(
                        kit::floating(theme)
                            .id("failures-dialog")
                            .role(Role::Dialog)
                            .aria_label(SharedString::from(title.clone()))
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .w(px(520.0))
                            .p(px(space::XL))
                            .flex()
                            .flex_col()
                            .gap(px(space::M))
                            .shadow_lg()
                            .child(kit::icon_tile(Icon::Alert, theme.warning, 40.0))
                            .child(
                                div()
                                    .pt(px(space::XS))
                                    .text_size(px(text_size::HEADING))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(text_size::BODY))
                                    .text_color(theme.text_secondary)
                                    .child(subtitle),
                            )
                            .child(
                                div()
                                    .id("failures-list")
                                    .max_h(px(320.0))
                                    .overflow_y_scroll()
                                    .border_t_1()
                                    .border_color(theme.separator)
                                    .children(rows),
                            )
                            .child(
                                div().pt(px(space::M)).flex().justify_end().child(
                                    kit::button("failures-close", "OK", Kind::Primary, true, theme)
                                        .track_focus(&self.dialog_focus)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close_failures(window, cx)
                                        })),
                                ),
                            ),
                    ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

/// What a confirmation asks, says and offers.
#[derive(Default)]
pub(super) struct Question {
    pub title: String,
    pub message: String,
    pub action: String,
    /// Nothing can be undone: the dialog wears the warning color.
    pub permanent: bool,
    /// The picture on top, when the question isn't about removing something.
    pub icon: Option<Icon>,
    /// The words on the button that keeps things as they are, when "Cancel" doesn't fit.
    pub cancel: Option<String>,
    /// Lines under the message, each a name and an amount, like a category and its size.
    pub details: Vec<(String, String)>,
}

/// The lines of a question's `details`, the name on the left and the amount on the right.
fn details_list(details: Vec<(String, String)>, theme: &Theme) -> impl IntoElement {
    div()
        .id("confirm-details")
        .max_h(px(220.0))
        .overflow_y_scroll()
        .border_t_1()
        .border_b_1()
        .border_color(theme.separator)
        .py(px(space::XS))
        .children(details.into_iter().map(|(name, amount)| {
            div()
                .py(px(space::XS))
                .flex()
                .justify_between()
                .gap(px(space::M))
                .child(div().min_w_0().truncate().child(name))
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.text_secondary)
                        .child(amount),
                )
        }))
}

/// Said once, the first time the window closes while the tray icon is on.
fn tray_notice() -> Question {
    Question {
        title: tr(
            "O AllClean continua na bandeja",
            "AllClean keeps running in the tray",
            "AllClean sigue en la bandeja",
        ),
        message: tr(
            "Fechar a janela não encerra o app. O ícone na bandeja mostra quanto dá para limpar e abre a janela de novo. Para encerrar, use Sair no menu do ícone. Dá para tirar o ícone nos Ajustes.",
            "Closing the window doesn't quit the app. The tray icon shows how much there is to clean up and opens the window again. To quit, use Quit in the icon's menu. You can turn the icon off in Settings.",
            "Cerrar la ventana no cierra la app. El icono de la bandeja muestra cuánto hay para limpiar y vuelve a abrir la ventana. Para salir, usa Salir en el menú del icono. Puedes quitar el icono en Ajustes.",
        ),
        action: tr("Fechar a janela", "Close the window", "Cerrar la ventana"),
        icon: Some(Icon::Info),
        cancel: Some(tr("Manter aberta", "Keep it open", "Mantenerla abierta")),
        ..Question::default()
    }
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
        ..Question::default()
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

/// "Empty from the Trash" and "Undo", for what the cleanup behind the toast moved there.
fn receipt_buttons(theme: &Theme, cx: &mut Context<Root>) -> AnyElement {
    let trash = trash_name();
    div()
        .flex()
        .flex_none()
        .gap(px(space::S))
        .child(
            kit::button(
                "toast-empty-receipt",
                tr(
                    &format!("Esvaziar da {trash}"),
                    &format!("Empty from {trash}"),
                    &format!("Vaciar de la {trash}"),
                ),
                Kind::Secondary,
                true,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.empty_receipt(cx))),
        )
        .child(
            kit::button(
                "toast-put-back",
                tr("Desfazer", "Undo", "Deshacer"),
                Kind::Secondary,
                true,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.put_back_receipt(cx))),
        )
        .into_any_element()
}
