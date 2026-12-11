//! Settings: General, Never delete, Updates and About.

use gpui::{Context, FontWeight, IntoElement, Role, SharedString, Window, div, prelude::*, px};

use crate::app::{Root, SettingsTab, UpdateStatus};
use crate::i18n::{self, tr};
use crate::settings::Appearance;
use crate::theme::{Theme, space, text_size};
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
            (SettingsTab::General, tr("Geral", "General")),
            (SettingsTab::NeverDelete, tr("Nunca apagar", "Never delete")),
            (SettingsTab::Updates, tr("Atualizações", "Updates")),
            (SettingsTab::About, tr("Sobre", "About")),
        ];
        let mut bar =
            kit::segments("settings-tabs", tr("Ajustes", "Settings"), theme).role(Role::TabList);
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
            SettingsTab::NeverDelete => self.protection_content(theme, cx).into_any_element(),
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
                    div()
                        .id("settings-title")
                        .role(Role::Heading)
                        .text_size(px(text_size::HEADING))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr("Ajustes", "Settings")),
                )
                .child(div().flex().child(bar))
                .child(content),
        )
    }

    fn general_tab(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let mut themes = kit::segments("theme-choice", tr("Tema", "Theme"), theme);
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
        let tray_missing = self.settings.show_tray && !self.tray_running();
        div()
            .flex()
            .flex_col()
            .gap(px(space::M))
            .child(kit::section_label(tr("Aparência", "Appearance"), theme))
            .child(
                kit::panel(theme)
                    .p(px(space::L))
                    .child(setting_row(tr("Tema", "Theme"), theme).child(themes)),
            )
            .child(div().pt(px(space::M)).child(kit::section_label(
                tr("Bandeja do sistema", "System tray"),
                theme,
            )))
            .child(
                kit::panel(theme).p(px(space::L)).child(
                    setting_row(
                        tr("Mostrar o AllClean na bandeja", "Show AllClean in the tray"),
                        theme,
                    )
                    .child(
                        kit::switch(
                            "show-tray",
                            self.settings.show_tray,
                            tr("Mostrar na bandeja", "Show in the tray"),
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_tray(cx))),
                    ),
                ),
            )
            .child(kit::footnote(
                if tray_missing {
                    tr(
                        "Esta área de trabalho não tem bandeja do sistema, então o ícone não aparece.",
                        "This desktop has no system tray, so the icon doesn't show.",
                    )
                } else {
                    tr(
                        "O ícone mostra quanto dá para liberar. Com ele ligado, fechar a janela deixa o AllClean aberto na bandeja.",
                        "The icon shows how much you can free. With it on, closing the window keeps AllClean in the tray.",
                    )
                },
                theme,
            ))
    }

    fn updates_tab(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let checking = self.update == UpdateStatus::Checking;
        let status: gpui::AnyElement = match &self.update {
            UpdateStatus::NotChecked => div()
                .text_color(theme.text_secondary)
                .child(tr("Ainda não verificado", "Not checked yet"))
                .into_any_element(),
            UpdateStatus::Checking => div()
                .flex()
                .items_center()
                .gap(px(space::S))
                .child(kit::spinner("update-spinner", theme))
                .child(tr("Procurando…", "Checking…"))
                .into_any_element(),
            UpdateStatus::UpToDate => div()
                .child(tr(
                    "Você está na versão mais nova",
                    "You're on the latest version",
                ))
                .into_any_element(),
            UpdateStatus::Available(release) => div()
                .flex()
                .items_center()
                .gap(px(space::M))
                .child(tr(
                    &format!("Versão {} disponível", release.version),
                    &format!("Version {} available", release.version),
                ))
                .child(
                    kit::button(
                        "download-update",
                        tr("Baixar no GitHub", "Download on GitHub"),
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
                        setting_row(tr("Versão instalada", "Installed version"), theme)
                            .child(div().text_color(theme.text_secondary).child(update::CURRENT)),
                    )
                    .child(kit::divider(theme))
                    .child(setting_row(tr("Situação", "Status"), theme).child(status))
                    .child(kit::divider(theme))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(space::M))
                            .child(
                                kit::button("check-now", tr("Procurar agora", "Check now"), Kind::Secondary, !checking, theme)
                                    .when(!checking, |b| {
                                        b.on_click(cx.listener(|this, _, _, cx| this.check_for_update(cx)))
                                    }),
                            )
                            .when_some(self.update_checked, |d, when| {
                                d.child(kit::footnote(
                                    tr(
                                        &format!("Última vez {}", i18n::relative(when)),
                                        &format!("Last checked {}", i18n::relative(when)),
                                    ),
                                    theme,
                                ))
                            }),
                    ),
            )
            .child(
                kit::panel(theme).p(px(space::L)).child(
                    setting_row(
                        tr("Procurar novas versões sozinho", "Check for new versions automatically"),
                        theme,
                    )
                    .child(
                        kit::switch(
                            "auto-update-check",
                            self.settings.check_for_updates,
                            tr("Procurar sozinho", "Check automatically"),
                            theme,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_update_checks(cx))),
                    ),
                ),
            )
            .child(kit::footnote(
                tr(
                    "O AllClean só pergunta ao GitHub (github.com/muchhugo/AllClean) qual é a versão mais nova. Ele não baixa nem instala nada sozinho.",
                    "AllClean only asks GitHub (github.com/muchhugo/AllClean) for the newest version. It never downloads or installs anything by itself.",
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
            )))
            .child(div().text_color(theme.text_secondary).child(tr(
                "Limpador de código aberto. Tudo que sai vai para a Lixeira.",
                &format!(
                    "Open source cleaner. Everything removed goes to the {}.",
                    crate::app::trash_name_en()
                ),
            )))
            .child(
                div()
                    .pt(px(space::S))
                    .child(tr("Feito por Hugo Masuk", "Made by Hugo Masuk")),
            )
            .child(
                div().pt(px(space::S)).flex().gap(px(space::S)).child(
                    kit::button(
                        "open-repo",
                        "github.com/muchhugo/AllClean",
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .role(Role::Link)
                    .on_click(cx.listener(|_, _, _, cx| cx.open_url(REPO_PAGE))),
                ),
            )
            .child(kit::footnote(tr("Licença MIT", "MIT License"), theme))
    }
}
