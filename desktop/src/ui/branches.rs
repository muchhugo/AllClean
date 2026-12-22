//! Branches and worktrees: linked worktrees that go to the Trash like any folder, and
//! merged branches that git deletes for good. Each tab has its own list and its own bar.

use std::ops::Range;
use std::time::{Duration, UNIX_EPOCH};

use allclean_engine::Category;
use allclean_engine::branches::{Branch, LinkedWorktree};
use gpui::{
    Context, FontWeight, IntoElement, SharedString, Window, div, prelude::*, px, uniform_list,
};

use crate::app::{Confirm, Phase, Root, trash_name};
use crate::i18n::{self, tr};
use crate::theme::{Theme, space, text_size};
use crate::tools::branches::{Tab, can_choose_branch, folder_name};
use crate::ui::category::{BAR_ROOM, ROW_HEIGHT, floating_bar};
use crate::ui::icons::Icon;
use crate::ui::kit::{self, Kind};
use crate::ui::overlays::Question;

impl Root {
    pub(super) fn branches_page(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.branches;
        let loaded = state.phase == Phase::Loaded && state.git_available;
        let tabs = kit::segments("branches-tabs", tr("Mostrar", "Show", "Mostrar"), theme)
            .child(
                kit::segment(
                    "branches-tab-worktrees",
                    tab_label(
                        "Worktrees",
                        "Worktrees",
                        "Worktrees",
                        state.worktrees.len(),
                        loaded,
                    ),
                    state.tab == Tab::Worktrees,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.set_branches_tab(Tab::Worktrees, cx))),
            )
            .child(
                kit::segment(
                    "branches-tab-branches",
                    tab_label(
                        "Branches",
                        "Branches",
                        "Ramas",
                        state.branches.len(),
                        loaded,
                    ),
                    state.tab == Tab::Branches,
                    theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.set_branches_tab(Tab::Branches, cx))),
            );
        let mut controls = kit::controls_row().child(tabs);
        if state.tab == Tab::Worktrees && loaded && state.worktrees.iter().any(|w| w.dirty) {
            controls = controls.child(self.include_dirty_toggle(theme, cx));
        }
        controls = controls.child(div().flex_1()).child(
            kit::button_with_icon(
                "branches-refresh",
                Icon::RotateCw,
                tr("Atualizar", "Refresh", "Actualizar"),
                Kind::Secondary,
                !state.deleting && !self.trashing,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.load_branches(cx))),
        );
        let header = div()
            .px(px(space::XL))
            .pt(px(space::XL))
            .pb(px(space::M))
            .child(
                kit::page_header(
                    Icon::GitBranch,
                    theme.tint(Category::Developer),
                    tr(
                        "Branches e worktrees",
                        "Branches and worktrees",
                        "Ramas y worktrees",
                    ),
                    tr(
                        "Worktrees esquecidos e branches que já entraram na principal, nos seus projetos.",
                        "Forgotten worktrees and branches already merged, in your projects.",
                        "Worktrees olvidados y ramas ya fusionadas, en tus proyectos.",
                    ),
                    theme,
                )
                .child(controls),
            );

        let count = match state.tab {
            Tab::Worktrees => state.worktrees.len(),
            Tab::Branches => state.branches.len(),
        };
        let body = if loaded && count > 0 {
            self.branches_list(count, cx).into_any_element()
        } else {
            self.branches_state(theme, cx).into_any_element()
        };
        let bar = (loaded && count > 0).then(|| match state.tab {
            Tab::Worktrees => self.worktrees_bar(theme, cx).into_any_element(),
            Tab::Branches => self.branches_bar(theme, cx).into_any_element(),
        });

        div()
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .child(header)
            .child(kit::divider(theme))
            .children(
                (state.tab == Tab::Branches && !state.refusals.is_empty())
                    .then(|| self.refusals_notice(theme, cx)),
            )
            .child(body)
            .children(bar)
    }

    fn branches_list(&self, count: usize, cx: &mut Context<Self>) -> impl IntoElement {
        uniform_list(
            "branches-list",
            count,
            cx.processor(|this, range: Range<usize>, _window: &mut Window, cx| {
                let theme = Theme::get(cx).clone();
                match this.branches.tab {
                    Tab::Worktrees => {
                        let end = range.end.min(this.branches.worktrees.len());
                        (range.start.min(end)..end)
                            .map(|i| {
                                let worktree = this.branches.worktrees[i].clone();
                                this.worktree_row(&worktree, &theme, cx).into_any_element()
                            })
                            .collect::<Vec<_>>()
                    }
                    Tab::Branches => {
                        let end = range.end.min(this.branches.branches.len());
                        (range.start.min(end)..end)
                            .map(|i| {
                                let branch = this.branches.branches[i].clone();
                                this.branch_row(&branch, &theme, cx).into_any_element()
                            })
                            .collect::<Vec<_>>()
                    }
                }
            }),
        )
        .flex_1()
        .pb(px(BAR_ROOM))
    }

    /// "Include ones with changes": a checkbox with its label, both clickable.
    fn include_dirty_toggle(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.branches.include_dirty;
        let label = tr(
            "Incluir com mudanças",
            "Include ones with changes",
            "Incluir con cambios",
        );
        div()
            .id("include-dirty")
            .flex()
            .items_center()
            .gap(px(space::S))
            .cursor_pointer()
            .child(kit::checkbox(
                "include-dirty-box",
                on,
                true,
                label.clone(),
                theme,
            ))
            .child(div().text_size(px(text_size::CALLOUT)).child(label))
            .on_click(cx.listener(move |this, _, _, cx| this.set_include_dirty(!on, cx)))
    }

    fn branches_state(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.branches;
        let message = kit::state_message(theme);
        match state.phase {
            Phase::Idle | Phase::Loading => message
                .child(kit::spinner("branches-spinner", theme))
                .child(kit::state_title(
                    tr(
                        "Olhando os repositórios…",
                        "Looking at the repositories…",
                        "Revisando los repositorios…",
                    ),
                    theme,
                )),
            Phase::Failed => message
                .child(kit::state_icon(Icon::Alert, theme.warning))
                .child(kit::state_title(
                    tr(
                        "Não deu para ler os repositórios.",
                        "The repositories couldn't be read.",
                        "No se pudieron leer los repositorios.",
                    ),
                    theme,
                ))
                .child(kit::state_action(
                    kit::button(
                        "retry-branches",
                        tr("Tentar de novo", "Try again", "Intentar de nuevo"),
                        Kind::Secondary,
                        true,
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.load_branches(cx))),
                )),
            Phase::Loaded if !state.git_available => message
                .child(kit::state_icon(Icon::GitBranch, theme.text_secondary))
                .child(kit::state_title(
                    tr(
                        "O git não foi encontrado neste computador.",
                        "git wasn't found on this computer.",
                        "No se encontró git en este equipo.",
                    ),
                    theme,
                )),
            Phase::Loaded => {
                let (title, detail) = match state.tab {
                    Tab::Worktrees => (
                        tr(
                            "Nenhum worktree extra",
                            "No extra worktrees",
                            "Ningún worktree extra",
                        ),
                        tr(
                            "Seus projetos usam só a pasta principal.",
                            "Your projects only use their main folder.",
                            "Tus proyectos solo usan su carpeta principal.",
                        ),
                    ),
                    Tab::Branches => (
                        tr(
                            "Nenhuma branch por aqui",
                            "No branches here",
                            "Ninguna rama por aquí",
                        ),
                        tr(
                            "Nada nos repositórios das suas pastas de projetos.",
                            "Nothing in the repositories of your project folders.",
                            "Nada en los repositorios de tus carpetas de proyectos.",
                        ),
                    ),
                };
                message
                    .child(kit::state_brush(theme))
                    .child(kit::state_title(title, theme))
                    .child(kit::state_detail(detail))
            }
        }
    }

    fn worktree_row(
        &self,
        worktree: &LinkedWorktree,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = &self.branches;
        let enabled = state.can_choose_worktree(worktree);
        let checked = enabled && state.chosen_worktrees.contains(&worktree.path);
        let path = worktree.path.clone();
        let name = folder_name(&worktree.path);
        let mut tags = Vec::new();
        if let Some(branch) = &worktree.branch {
            tags.push(kit::tag(branch.clone(), theme.text_secondary));
        }
        if worktree.dirty {
            tags.push(kit::tag(
                tr("Com mudanças", "Has changes", "Con cambios"),
                theme.warning,
            ));
        }
        if worktree.prunable {
            tags.push(kit::tag(
                tr("Pasta sumiu", "Folder is gone", "La carpeta ya no está"),
                theme.text_secondary,
            ));
        }
        let detail = tr(
            &format!("De {}", folder_name(&worktree.repo)),
            &format!("From {}", folder_name(&worktree.repo)),
            &format!("De {}", folder_name(&worktree.repo)),
        ) + " · "
            + &crate::settings::tilde(std::path::Path::new(&worktree.path));
        row_shell(format!("worktree:{}", worktree.path), theme)
            .when(enabled, |row| {
                let path = path.clone();
                row.cursor_pointer().on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.set_worktree_chosen(&path, !checked, cx)
                    }),
                )
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("worktree-check:{}", worktree.path)),
                    checked,
                    enabled,
                    name.clone(),
                    theme,
                )
                .when(enabled, |c| {
                    c.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_worktree_chosen(&path, !checked, cx)
                    }))
                }),
            )
            .child(kit::icon_tile(
                Icon::Folder,
                theme.tint(Category::Developer),
                32.0,
            ))
            .child(title_and_detail(name, tags, detail, theme))
            .child(age_column(worktree.last_commit, theme))
            .when(!worktree.prunable, |row| {
                row.child(self.reveal_button(
                    &worktree.path,
                    &folder_name(&worktree.path),
                    theme,
                    cx,
                ))
            })
            .when(worktree.prunable, |row| {
                row.child(div().w(px(28.0)).flex_none())
            })
    }

    fn branch_row(
        &self,
        branch: &Branch,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let enabled = can_choose_branch(branch);
        let checked = enabled && self.branches.is_branch_chosen(branch);
        let (repo, name) = (branch.repo.clone(), branch.name.clone());
        let main = branch
            .default_branch
            .as_deref()
            .map(|d| d.rsplit('/').next().unwrap_or(d).to_string())
            .unwrap_or_else(|| "main".into());
        let mut tags = Vec::new();
        if branch.is_current {
            tags.push(kit::tag(tr("Atual", "Current", "Actual"), theme.brand));
        } else if branch.checked_out {
            tags.push(kit::tag(
                tr("Num worktree", "In a worktree", "En un worktree"),
                theme.text_secondary,
            ));
        }
        if branch.merged {
            tags.push(kit::tag(
                tr(
                    &format!("Já está em {main}"),
                    &format!("Merged into {main}"),
                    &format!("Ya está en {main}"),
                ),
                theme.tint(Category::Developer),
            ));
        } else if branch.squash_merged {
            tags.push(kit::tag(
                tr(
                    &format!("Mesclada por squash em {main}"),
                    &format!("Squash merged into {main}"),
                    &format!("Fusionada con squash en {main}"),
                ),
                theme.tint(Category::Developer),
            ));
        } else if let Some(ahead) = branch.ahead.filter(|a| *a > 0) {
            let commits = i18n::count(
                ahead as usize,
                ("commit", "commits"),
                ("commit", "commits"),
                ("commit", "commits"),
            );
            tags.push(kit::tag(
                tr(
                    &format!("{commits} fora de {main}"),
                    &format!("{commits} not in {main}"),
                    &format!("{commits} fuera de {main}"),
                ),
                theme.warning,
            ));
        }
        if branch.upstream_gone {
            tags.push(kit::tag(
                tr("Remota sumiu", "Remote is gone", "La remota ya no está"),
                theme.text_secondary,
            ));
        }
        let detail = if branch.subject.is_empty() {
            folder_name(&branch.repo)
        } else {
            format!("{} · {}", folder_name(&branch.repo), branch.subject)
        };
        row_shell(format!("branch:{}:{}", branch.repo, branch.name), theme)
            .when(enabled, |row| {
                let (repo, name) = (repo.clone(), name.clone());
                row.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_branch_chosen(&repo, &name, !checked, cx)
                    }))
            })
            .child(
                kit::checkbox(
                    SharedString::from(format!("branch-check:{}:{}", branch.repo, branch.name)),
                    checked,
                    enabled,
                    branch.name.clone(),
                    theme,
                )
                .when(enabled, |c| {
                    c.on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.set_branch_chosen(&repo, &name, !checked, cx)
                    }))
                }),
            )
            .child(kit::icon_tile(
                Icon::GitBranch,
                theme.tint(Category::Developer),
                32.0,
            ))
            .child(title_and_detail(branch.name.clone(), tags, detail, theme))
            .child(age_column(branch.last_commit, theme))
    }

    fn worktrees_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.branches.chosen_worktrees().count();
        let summary = if count == 0 {
            i18n::nothing_selected()
        } else {
            i18n::count(
                count,
                ("selecionado", "selecionados"),
                ("selected", "selected"),
                ("seleccionado", "seleccionados"),
            )
        };
        let dirty = self.branches.chosen_dirty();
        let detail = if dirty > 0 {
            tr(
                &format!("{dirty} com mudanças que não estão em nenhum commit."),
                &format!("{dirty} with changes not in any commit."),
                &format!("{dirty} con cambios que no están en ningún commit."),
            )
        } else {
            tr(
                "A pasta sai e a branch continua no repositório.",
                "The folder goes and the branch stays in the repository.",
                "La carpeta se va y la rama sigue en el repositorio.",
            )
        };
        self.action_bar(
            summary,
            Some(detail),
            count > 0 && !self.trashing,
            Confirm::Worktrees,
            theme,
            cx,
        )
    }

    fn branches_bar(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.branches.chosen_branches().count();
        let enabled = count > 0 && !self.branches.deleting;
        let summary = if count == 0 {
            i18n::nothing_selected()
        } else {
            i18n::count(
                count,
                ("selecionada", "selecionadas"),
                ("selected", "selected"),
                ("seleccionada", "seleccionadas"),
            )
        };
        floating_bar(
            summary,
            Some(tr(
                "Branches apagadas não vão para a Lixeira.",
                &format!("Deleted branches don't go to the {}.", trash_name()),
                &format!("Las ramas borradas no van a la {}.", trash_name()),
            )),
            self.branches
                .deleting
                .then(|| tr("Apagando…", "Deleting…", "Borrando…")),
            kit::button(
                "delete-branches",
                tr("Apagar branches…", "Delete branches…", "Borrar ramas…"),
                Kind::Danger,
                enabled,
                theme,
            )
            .when(enabled, |b| {
                b.on_click(cx.listener(|this, _, window, cx| {
                    this.ask_confirm(Confirm::DeleteBranches, window, cx)
                }))
            })
            .into_any_element(),
            theme,
        )
    }

    /// What git said about the branches it would not delete.
    fn refusals_notice(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let refusals = &self.branches.refusals;
        let mut lines = div().flex().flex_col().gap(px(2.0));
        for refusal in refusals {
            lines = lines.child(
                div()
                    .text_size(px(text_size::CAPTION))
                    .text_color(theme.text_secondary)
                    .child(format!("{}: {}", refusal.name, refusal.message)),
            );
        }
        div().px(px(space::XL)).pt(px(space::M)).child(
            kit::panel(theme)
                .p(px(space::M))
                .flex()
                .items_start()
                .gap(px(space::M))
                .child(kit::icon(Icon::Alert, 16.0, theme.warning))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(space::XS))
                        .child(div().font_weight(FontWeight::MEDIUM).child(tr(
                            &format!("O git não apagou {}:", refusals.len()),
                            &format!("git didn't delete {}:", refusals.len()),
                            &format!("git no borró {}:", refusals.len()),
                        )))
                        .child(lines),
                )
                .child(
                    kit::icon_button(
                        "dismiss-refusals",
                        Icon::X,
                        tr("Fechar", "Close", "Cerrar"),
                        theme,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss_refusals(cx))),
                ),
        )
    }

    /// The question before worktrees go: they have no size, so it counts them.
    pub(super) fn worktrees_question(&self) -> Question {
        let count = self.branches.chosen_worktrees().count();
        let dirty = self.branches.chosen_dirty();
        let permanent = self.settings.cleanup_mode.is_permanent();
        let what = i18n::count(
            count,
            ("worktree", "worktrees"),
            ("worktree", "worktrees"),
            ("worktree", "worktrees"),
        );
        let mut message = worktrees_message(count == 1, permanent);
        if dirty > 0 {
            message.push(' ');
            message.push_str(&tr(
                &format!("{dirty} têm mudanças que não estão em nenhum commit."),
                &format!("{dirty} have changes that aren't in any commit."),
                &format!("{dirty} tienen cambios que no están en ningún commit."),
            ));
        }
        Question {
            title: if permanent {
                tr(
                    &format!("Apagar {what} para sempre?"),
                    &format!("Delete {what} forever?"),
                    &format!("¿Borrar {what} para siempre?"),
                )
            } else {
                tr(
                    &format!("Mover {what} à Lixeira?"),
                    &format!("Move {what} to the {}?", trash_name()),
                    &format!("¿Mover {what} a la {}?", trash_name()),
                )
            },
            message,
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

    /// Deleted branches don't go to the Trash, so the question says so plainly.
    pub(super) fn delete_branches_question(&self) -> Question {
        let count = self.branches.chosen_branches().count();
        let what = i18n::count(
            count,
            ("branch", "branches"),
            ("branch", "branches"),
            ("rama", "ramas"),
        );
        Question {
            title: tr(
                &format!("Apagar {what}?"),
                &format!("Delete {what}?"),
                &format!("¿Borrar {what}?"),
            ),
            message: delete_branches_message(self.branches.chosen_squashed()),
            action: tr(
                &format!("Apagar {what}"),
                &format!("Delete {what}"),
                &format!("Borrar {what}"),
            ),
            permanent: true,
            ..Question::default()
        }
    }
}

/// What deleting branches means. Squash merged ones lose their own commits (their changes
/// are already in the main branch), so the question says so and how many there are.
fn delete_branches_message(squashed: usize) -> String {
    let trash = trash_name();
    if squashed == 0 {
        return tr(
            "Branches apagadas não vão para a Lixeira e não dá para restaurar por ela. O git só apaga as que já entraram na principal, então nenhum commit se perde.",
            &format!(
                "Deleted branches don't go to the {trash} and can't be restored from it. git only deletes merged ones, so no commit is lost."
            ),
            &format!(
                "Las ramas borradas no van a la {trash} y no se pueden restaurar desde ella. git solo borra las ya fusionadas, así que no se pierde ningún commit."
            ),
        );
    }
    let which = i18n::count(
        squashed,
        ("foi mesclada", "foram mescladas"),
        ("was squash merged", "were squash merged"),
        ("fue fusionada", "fueron fusionadas"),
    );
    tr(
        &format!(
            "Branches apagadas não vão para a Lixeira e não dá para restaurar por ela. {which} por squash: todas as mudanças já estão na principal, mas os commits originais delas deixam de existir. O AllClean confere isso de novo antes de apagar."
        ),
        &format!(
            "Deleted branches don't go to the {trash} and can't be restored from it. {which}: all their changes are in the main branch, but their original commits go away. AllClean checks this again before deleting."
        ),
        &format!(
            "Las ramas borradas no van a la {trash} y no se pueden restaurar desde ella. {which} con squash: todos sus cambios ya están en la principal, pero sus commits originales dejan de existir. AllClean lo revisa otra vez antes de borrar."
        ),
    )
}

/// What happens to the folders and their branches, for one worktree or several.
fn worktrees_message(one: bool, permanent: bool) -> String {
    let trash = trash_name();
    match (one, permanent) {
        (true, false) => tr(
            "A pasta vai para a Lixeira e o git deixa de contar com ela. A branch continua no repositório.",
            &format!(
                "The folder goes to the {trash} and git stops counting on it. The branch stays in the repository."
            ),
            &format!(
                "La carpeta va a la {trash} y git deja de contar con ella. La rama sigue en el repositorio."
            ),
        ),
        (false, false) => tr(
            "As pastas vão para a Lixeira e o git deixa de contar com elas. As branches continuam no repositório.",
            &format!(
                "The folders go to the {trash} and git stops counting on them. The branches stay in the repository."
            ),
            &format!(
                "Las carpetas van a la {trash} y git deja de contar con ellas. Las ramas siguen en el repositorio."
            ),
        ),
        (true, true) => tr(
            "A pasta será apagada agora, sem passar pela Lixeira. Isso não pode ser desfeito. A branch continua no repositório.",
            "The folder will be deleted now. This can't be undone. The branch stays in the repository.",
            "La carpeta se borrará ahora. Esto no se puede deshacer. La rama sigue en el repositorio.",
        ),
        (false, true) => tr(
            "As pastas serão apagadas agora, sem passar pela Lixeira. Isso não pode ser desfeito. As branches continuam no repositório.",
            "The folders will be deleted now. This can't be undone. The branches stay in the repository.",
            "Las carpetas se borrarán ahora. Esto no se puede deshacer. Las ramas siguen en el repositorio.",
        ),
    }
}

/// "Worktrees (3)" once the list is in.
fn tab_label(pt: &str, en: &str, es: &str, count: usize, loaded: bool) -> String {
    let name = tr(pt, en, es);
    if loaded {
        format!("{name} ({count})")
    } else {
        name
    }
}

fn row_shell(id: String, theme: &Theme) -> gpui::Stateful<gpui::Div> {
    let hover = theme.text.opacity(0.035);
    div()
        .id(SharedString::from(id))
        .w_full()
        .h(px(ROW_HEIGHT + space::S))
        .flex_none()
        .hover(move |s| s.bg(hover))
        .px(px(space::XL))
        .flex()
        .items_center()
        .gap(px(space::M))
}

fn title_and_detail(
    title: String,
    tags: Vec<gpui::Div>,
    detail: String,
    theme: &Theme,
) -> impl IntoElement {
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
                        .flex_shrink(1.0)
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(title),
                )
                .children(tags),
        )
        .child(
            div()
                .text_size(px(text_size::CAPTION))
                .text_color(theme.text_secondary)
                .truncate()
                .child(detail),
        )
}

/// When the last commit was, on the right, or nothing when git didn't say.
fn age_column(last_commit: Option<f64>, theme: &Theme) -> impl IntoElement {
    let when = last_commit
        .filter(|secs| secs.is_finite() && *secs > 0.0)
        .map(|secs| i18n::relative(UNIX_EPOCH + Duration::from_secs_f64(secs)));
    div()
        .w(px(110.0))
        .flex_none()
        .flex()
        .justify_end()
        .text_size(px(text_size::CAPTION))
        .text_color(theme.text_secondary)
        .children(when)
}
