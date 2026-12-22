//! Settings: General, Never delete, Updates and About.

use gpui::{Context, FontWeight, IntoElement, Role, SharedString, Window, div, prelude::*, px};

use crate::app::{Root, SettingsTab, UpdateStatus, file_manager, trash_name};
use crate::i18n::{self, tr};
use crate::settings::{Appearance, CleanupMode, Language};
use crate::theme::{Theme, space, text_size};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};
use crate::ui::protection::setting_row;
use crate::update;

const REPO_PAGE: &str = "https://github.com/muchhugo/AllClean";

impl Root {
    pub(super) fn settings_page(
        &self,
        theme: &Theme,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let tabs = [
            (SettingsTab::General, tr("Geral", "General", "General")),
            (
                SettingsTab::NeverDelete,
                tr("Nunca apagar", "Never delete", "Nunca borrar"),
            ),
            (
                SettingsTab::Updates,
                tr("Atualizações", "Updates", "Actualizaciones"),
            ),
            (SettingsTab::About, tr("Sobre", "About", "Acerca de")),
        ];
        let mut bar = kit::segments("settings-tabs", tr("Ajustes", "Settings", "Ajustes"), theme)
            .role(Role::TabList);
        for (tab, label) in tabs {
            bar = bar.child(
                kit::segment(
                    SharedString::from(format!("tab-{tab:?}")),
                    label,
                    self.settings_tab == tab,
                    theme,
                )
                .role(Role::Tab)
                .aria_selected(self.settings_tab == tab)
                .on_click(cx.listener(move |this, _, _, cx| this.open_settings(tab, cx))),
            );
        }
        let content = match self.settings_tab {
            SettingsTab::General => self.general_tab(theme, cx).into_any_element(),
            SettingsTab::NeverDelete => div()
                .flex()
                .flex_col()
                .gap(px(space::M))
                .child(kit::footnote(
                    tr(
                        "O que estiver aqui nunca aparece na análise e nunca é apagado.",
                        "Anything here never shows up in a scan and is never deleted.",
                        "Lo que esté aquí nunca aparece en un análisis y nunca se borra.",
                    ),
                    theme,
                ))
                .child(self.protection_content(theme, cx))
                .into_any_element(),
            SettingsTab::Updates => self.updates_tab(theme, cx).into_any_element(),
            SettingsTab::About => self.about_tab(theme, cx).into_any_element(),
        };
        div().id("settings").size_full().overflow_y_scroll().child(
            div()
                .p(px(space::XL))
                .max_w(px(820.0))
                .flex()
                .flex_col()
                .gap(px(space::L))
                .child(
                    kit::page_header(
                        Icon::Settings,
                        theme.brand,
                        tr("Ajustes", "Settings", "Ajustes"),
                        tr(
                            "Como limpar, tema, idioma, inicialização e atualizações.",
                            "How to clean, theme, language, startup and updates.",
                            "Cómo limpiar, tema, idioma, inicio y actualizaciones.",
                        ),
                        theme,
                    )
                    .child(kit::controls_row().child(bar)),
                )
                .child(content),
        )
    }

    fn general_tab(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut themes = kit::segments("theme-choice", tr("Tema", "Theme", "Tema"), theme);
        for appearance in Appearance::ALL {
            themes = themes.child(
                kit::segment(
                    SharedString::from(format!("theme-{appearance:?}")),
                    appearance.title(),
                    self.settings.appearance == appearance,
                    theme,
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_appearance(appearance, window, cx)
                })),
            );
        }
        let mut languages =
            kit::segments("language-choice", tr("Idioma", "Language", "Idioma"), theme);
        for language in Language::ALL {
            languages = languages.child(
                kit::segment(
                    SharedString::from(format!("language-{language:?}")),
                    language.title(),
                    self.settings.language == language,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.set_language(language, cx))),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(self.cleanup_mode_section(theme, cx))
            .child(
                div()
                    .pt(px(space::M))
                    .child(self.privacy_section(theme, cx)),
            )
            .child(div().pt(px(space::M)).child(kit::section_label(
                tr("Aparência", "Appearance", "Apariencia"),
                theme,
            )))
            .child(
                kit::panel(theme)
                    .p(px(space::L))
                    .child(setting_row(tr("Tema", "Theme", "Tema"), theme).child(themes)),
            )
            .child(div().pt(px(space::M)).child(kit::section_label(
                tr("Idioma", "Language", "Idioma"),
                theme,
            )))
            .child(
                kit::panel(theme).p(px(space::L)).child(
                    setting_row(
                        tr("Idioma do app", "App language", "Idioma de la app"),
                        theme,
                    )
                    .child(languages),
                ),
            )
            .child(kit::footnote(
                tr(
                    "Os itens já encontrados trocam de idioma na próxima análise.",
                    "Items already found switch language on the next scan.",
                    "Los elementos ya encontrados cambian de idioma en el próximo análisis.",
                ),
                theme,
            ))
            .child(div().pt(px(space::M)).child(self.system_section(theme, cx)))
            .child(div().pt(px(space::M)).child(self.alerts_section(theme, cx)))
    }

    /// The low space alert and the weekly reminder. Neither ever cleans by itself.
    fn alerts_section(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let low_space = tr(
            "Avisar quando o disco tiver pouco espaço",
            "Tell me when the disk is low on space",
            "Avisarme cuando el disco tenga poco espacio",
        );
        let reminder = tr(
            "Lembrar de analisar uma vez por semana",
            "Remind me to scan once a week",
            "Recordarme analizar una vez por semana",
        );
        let rows = kit::panel(theme)
            .p(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(
                setting_row(low_space.clone(), theme).child(
                    kit::switch(
                        "low-space-alert",
                        self.settings.low_space_alert,
                        low_space,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_low_space_alert(cx))),
                ),
            )
            .child(kit::divider(theme))
            .child(
                setting_row(reminder.clone(), theme).child(
                    kit::switch(
                        "scan-reminder",
                        self.settings.scan_reminder,
                        reminder,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_scan_reminder(cx))),
                ),
            );
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(kit::section_label(tr("Avisos", "Alerts", "Avisos"), theme))
            .child(rows)
            .child(kit::footnote(
                tr(
                    "O aviso vem uma vez quando sobra menos de 10% do disco (no máximo 10 GB) e só volta depois que o espaço se recupera. Nenhum dos dois limpa nada sozinho.",
                    "The alert comes once when less than 10% of the disk is free (10 GB at most) and only again after the space recovers. Neither one cleans anything by itself.",
                    "El aviso llega una vez cuando queda menos del 10% del disco (10 GB como máximo) y solo vuelve después de que el espacio se recupere. Ninguno de los dos limpia nada por sí solo.",
                ),
                theme,
            ))
    }

    /// Starting with the computer and the tray icon, which go together: a start with the
    /// computer waits in the tray.
    fn system_section(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let tray_missing =
            !self.tray_supported || (self.settings.show_tray && !self.tray_running());
        let mut rows = kit::panel(theme)
            .p(px(space::L))
            .flex()
            .flex_col()
            .gap(px(space::M));
        if crate::autostart::SUPPORTED {
            rows = rows
                .child(
                    setting_row(start_with_computer_label(), theme).child(
                        kit::switch(
                            "start-with-computer",
                            self.starts_with_computer,
                            start_with_computer_label(),
                            theme,
                        )
                        .on_click(
                            cx.listener(|this, _, _, cx| this.toggle_start_with_computer(cx)),
                        ),
                    ),
                )
                .child(kit::divider(theme));
        }
        rows = rows.child(
            setting_row(
                tr(
                    "Mostrar o AllClean na bandeja",
                    "Show AllClean in the tray",
                    "Mostrar AllClean en la bandeja",
                ),
                theme,
            )
            .child(
                kit::switch(
                    "show-tray",
                    self.settings.show_tray && self.tray_supported,
                    tr(
                        "Mostrar na bandeja",
                        "Show in the tray",
                        "Mostrar en la bandeja",
                    ),
                    theme,
                )
                // Without a tray there is nothing to switch on.
                .when(!self.tray_supported, |s| {
                    s.opacity(0.45).tab_stop(false).cursor_default()
                })
                .when(self.tray_supported, |s| {
                    s.on_click(cx.listener(|this, _, _, cx| this.toggle_tray(cx)))
                }),
            ),
        );
        let note = if tray_missing {
            tr(
                "Esta área de trabalho não tem bandeja do sistema, então o ícone não aparece e o AllClean abre com a janela.",
                "This desktop has no system tray, so the icon doesn't show and AllClean opens with its window.",
                "Este escritorio no tiene bandeja del sistema, así que el icono no aparece y AllClean se abre con su ventana.",
            )
        } else {
            tr(
                "Ao iniciar com o computador, o AllClean fica só na bandeja até você abrir. O ícone mostra quanto dá para limpar.",
                "When it starts with the computer, AllClean waits in the tray until you open it. The icon shows how much there is to clean up.",
                "Al iniciar con el equipo, AllClean espera en la bandeja hasta que lo abras. El icono muestra cuánto hay para limpiar.",
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(kit::section_label(
                tr("Sistema", "System", "Sistema"),
                theme,
            ))
            .child(rows)
            .child(kit::footnote(note, theme))
    }

    /// The switch for the Privacy category, off unless turned on, with what it removes.
    fn privacy_section(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let label = tr(
            "Mostrar limpeza de privacidade",
            "Show privacy cleanup",
            "Mostrar limpieza de privacidad",
        );
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(kit::section_label(
                tr("Privacidade", "Privacy", "Privacidad"),
                theme,
            ))
            .child(
                kit::panel(theme).p(px(space::L)).child(
                    setting_row(label.clone(), theme).child(
                        kit::switch("show-privacy", self.settings.show_privacy, label, theme)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_privacy(cx))),
                    ),
                ),
            )
            .child(kit::footnote(privacy_note(), theme))
    }

    /// Trash or delete forever. Choosing "forever" asks first, in `set_cleanup_mode`.
    fn cleanup_mode_section(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.settings.cleanup_mode;
        let mut modes = kit::segments(
            "cleanup-mode",
            tr("Ao limpar", "When cleaning", "Al limpiar"),
            theme,
        );
        for mode in CleanupMode::ALL {
            let selected = current == mode;
            modes = modes.child(
                kit::segment(
                    SharedString::from(format!("cleanup-{mode:?}")),
                    mode.title(),
                    selected,
                    theme,
                )
                .when(selected && mode.is_permanent(), |s| {
                    s.text_color(theme.danger)
                })
                .on_click(
                    cx.listener(move |this, _, window, cx| this.set_cleanup_mode(mode, window, cx)),
                ),
            );
        }
        let note = if current.is_permanent() {
            tr(
                "O que você limpar é apagado na hora e não dá para desfazer. O AllClean sempre pergunta antes.",
                &format!(
                    "What you clean is deleted right away, without the {}, and can't be undone. AllClean always asks first.",
                    trash_name()
                ),
                &format!(
                    "Lo que limpies se borra al momento, sin pasar por la {}, y no se puede deshacer. AllClean siempre pregunta antes.",
                    trash_name()
                ),
            )
        } else {
            tr(
                &format!(
                    "O que você limpar vai para a Lixeira, e dá para restaurar pelo {}.",
                    file_manager()
                ),
                &format!(
                    "What you clean goes to the {}, and you can restore it from the {}.",
                    trash_name(),
                    file_manager()
                ),
                &format!(
                    "Lo que limpies va a la {}, y puedes restaurarlo desde el {}.",
                    trash_name(),
                    file_manager()
                ),
            )
        };
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(kit::section_label(
                tr("Ao limpar", "When cleaning", "Al limpiar"),
                theme,
            ))
            .child(
                kit::panel(theme).p(px(space::L)).child(
                    setting_row(
                        tr(
                            "O que acontece com o que você limpa",
                            "What happens to what you clean",
                            "Qué pasa con lo que limpias",
                        ),
                        theme,
                    )
                    .child(modes),
                ),
            )
            .child(kit::footnote(note, theme))
    }

    fn updates_tab(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let checking = self.update == UpdateStatus::Checking;
        let status: gpui::AnyElement = match &self.update {
            UpdateStatus::NotChecked => div()
                .text_color(theme.text_secondary)
                .child(tr(
                    "Ainda não verificado",
                    "Not checked yet",
                    "Aún no comprobado",
                ))
                .into_any_element(),
            UpdateStatus::Checking => div()
                .flex()
                .items_center()
                .gap(px(space::S))
                .child(kit::spinner("update-spinner", theme))
                .child(tr("Procurando…", "Checking…", "Buscando…"))
                .into_any_element(),
            UpdateStatus::UpToDate => div()
                .child(tr(
                    "Você está na versão mais nova",
                    "You're on the latest version",
                    "Tienes la versión más reciente",
                ))
                .into_any_element(),
            UpdateStatus::Available(release) => div()
                .flex()
                .items_center()
                .gap(px(space::M))
                .child(tr(
                    &format!("Versão {} disponível", release.version),
                    &format!("Version {} available", release.version),
                    &format!("Versión {} disponible", release.version),
                ))
                .child(
                    kit::button(
                        "download-update",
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
                .into_any_element(),
            UpdateStatus::Failed => div()
                .text_color(theme.warning)
                .child(tr(
                    "Não deu para falar com o GitHub agora.",
                    "Couldn't reach GitHub right now.",
                    "No se pudo conectar con GitHub ahora.",
                ))
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(
                kit::panel(theme)
                    .p(px(space::L))
                    .flex()
                    .flex_col()
                    .gap(px(space::M))
                    .child(
                        setting_row(tr("Versão instalada", "Installed version", "Versión instalada"), theme)
                            .child(div().text_color(theme.text_secondary).child(update::CURRENT)),
                    )
                    .child(kit::divider(theme))
                    .child(setting_row(tr("Situação", "Status", "Estado"), theme).child(status))
                    .child(kit::divider(theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::M))
                            .child(
                                kit::button("check-now", tr("Procurar agora", "Check now", "Buscar ahora"), Kind::Secondary, !checking, theme)
                                    .when(!checking, |b| {
                                        b.on_click(cx.listener(|this, _, _, cx| this.check_for_update(cx)))
                                    }),
                            )
                            .when_some(self.update_checked, |d, when| {
                                d.child(kit::footnote(
                                    tr(
                                        &format!("Última vez {}", i18n::relative(when)),
                                        &format!("Last checked {}", i18n::relative(when)), &format!("Última comprobación {}", i18n::relative(when)),
                                    ),
                                    theme,
                                ))
                            }),
                    ),
            )
            .child(
                kit::panel(theme).p(px(space::L)).child(
                    setting_row(
                        tr("Procurar novas versões sozinho", "Check for new versions automatically", "Buscar versiones nuevas automáticamente"),
                        theme,
                    )
                    .child(
                        kit::switch(
                            "auto-update-check",
                            self.settings.check_for_updates,
                            tr("Procurar sozinho", "Check automatically", "Buscar automáticamente"),
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_update_checks(cx))),
                    ),
                ),
            )
            .child(kit::footnote(
                tr(
                    "O AllClean só pergunta ao GitHub (github.com/muchhugo/AllClean) qual é a versão mais nova. Ele não baixa nem instala nada sozinho.",
                    "AllClean only asks GitHub (github.com/muchhugo/AllClean) for the newest version. It never downloads or installs anything by itself.", "AllClean solo le pregunta a GitHub (github.com/muchhugo/AllClean) cuál es la versión más reciente. Nunca descarga ni instala nada por su cuenta.",
                ),
                theme,
            ))
    }

    fn about_tab(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        kit::panel(theme)
            .p(px(space::XXL))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(space::S))
            .child(kit::brand_tile(96.0))
            .child(
                div()
                    .pt(px(space::S))
                    .text_size(px(text_size::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("AllClean"),
            )
            .child(div().text_color(theme.text_secondary).child(tr(
                &format!(
                    "Versão {} · motor {}",
                    update::CURRENT,
                    env!("ALLCLEAN_ENGINE_VERSION")
                ),
                &format!(
                    "Version {} · engine {}",
                    update::CURRENT,
                    env!("ALLCLEAN_ENGINE_VERSION")
                ),
                &format!(
                    "Versión {} · motor {}",
                    update::CURRENT,
                    env!("ALLCLEAN_ENGINE_VERSION")
                ),
            )))
            .child(div().text_color(theme.text_secondary).child(tr(
                "Limpador de código aberto. Por padrão, tudo que sai vai para a Lixeira.",
                &format!(
                    "Open source cleaner. By default, everything removed goes to the {}.",
                    crate::app::trash_name_en()
                ),
                &format!(
                    "Limpiador de código abierto. Por defecto, todo lo que se elimina va a la {}.",
                    crate::app::trash_name_es()
                ),
            )))
            .child(div().pt(px(space::S)).child(tr(
                "Feito por Hugo Masuk",
                "Made by Hugo Masuk",
                "Hecho por Hugo Masuk",
            )))
            .child(
                div()
                    .pt(px(space::S))
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(space::S))
                    .child(
                        kit::button(
                            "open-repo",
                            "github.com/muchhugo/AllClean",
                            Kind::Secondary,
                            true,
                            theme,
                        )
                        .role(Role::Link)
                        .on_click(cx.listener(|_, _, _, cx| cx.open_url(REPO_PAGE))),
                    )
                    .child(
                        kit::button(
                            "show-tour",
                            tr(
                                "Ver apresentação de novo",
                                "See the tour again",
                                "Ver la presentación otra vez",
                            ),
                            Kind::Secondary,
                            true,
                            theme,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.show_tour(window, cx))),
                    ),
            )
            .child(kit::footnote(
                tr("Licença MIT", "MIT License", "Licencia MIT"),
                theme,
            ))
    }
}

/// "Start with Windows" on Windows, "Start with the computer" elsewhere.
/// What turning on the privacy cleanup means, said before it is on.
pub(super) fn privacy_note() -> String {
    tr(
        "Mostra uma categoria com o histórico e os cookies dos navegadores e as listas de itens recentes. Limpar os cookies tira você de todos os sites naquele navegador. Nada vem marcado, só dá para limpar com o navegador fechado, e senhas salvas, favoritos, extensões e preenchimento automático nunca saem. No Firefox, o histórico fica junto com os favoritos, então ele só pode ser apagado pelo próprio Firefox.",
        "Shows a category with the browsers' history and cookies and the lists of recent items. Clearing cookies signs you out of every site in that browser. Nothing comes ticked, a browser must be closed to be cleaned, and saved passwords, bookmarks, extensions and autofill never go. Firefox keeps its history together with the bookmarks, so only Firefox itself can clear it.",
        "Muestra una categoría con el historial y las cookies de los navegadores y las listas de elementos recientes. Borrar las cookies cierra tu sesión en todos los sitios de ese navegador. Nada viene marcado, el navegador tiene que estar cerrado para limpiarlo, y las contraseñas guardadas, los marcadores, las extensiones y el autocompletado nunca se borran. Firefox guarda su historial junto con los marcadores, así que solo Firefox puede borrarlo.",
    )
}

pub(super) fn start_with_computer_label() -> String {
    if cfg!(windows) {
        tr(
            "Iniciar com o Windows",
            "Start with Windows",
            "Iniciar con Windows",
        )
    } else {
        tr(
            "Iniciar com o computador",
            "Start with the computer",
            "Iniciar con el equipo",
        )
    }
}
