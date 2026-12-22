//! The app uninstaller for Windows and Linux: removes a program the way it was installed
//! (its own uninstaller, Flatpak, Snap, or the AppImage file), then offers what it left
//! behind. Leftovers go through the same cleanup as everything else, so the guard, the
//! "never delete" list and the Trash or permanent mode all apply.

use std::collections::HashSet;

use allclean_engine::TrashTarget;
use allclean_engine::programs::{
    LeftoversRequest, Program, ProgramLeftover, ProgramsRequest, Removal, UninstallOutcome,
    UninstallRequest, UninstallResult, list_programs, program_leftovers, uninstall_program,
};
use gpui::Context;

use crate::app::{CleanPlan, Phase, Root};
use crate::i18n::tr;

/// Windows' own page for removing apps, for programs whose uninstaller can't be started
/// safely from here.
pub const WINDOWS_APPS_PAGE: &str = "ms-settings:appsfeatures";

/// Where the open program stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// Nothing done yet.
    #[default]
    Ready,
    /// Its uninstaller is running.
    Removing,
    /// It is removed elsewhere: from a terminal with `command`, or in Windows' Settings.
    Elsewhere {
        command: Option<String>,
    },
    /// The uninstaller ended, but the program is still installed.
    StillInstalled,
    /// The person said no to the administrator prompt.
    Cancelled,
    /// It could not be removed. `command`, when given, does it from a terminal.
    Failed {
        command: Option<String>,
    },
    Searching,
    /// The leftovers are listed.
    Leftovers,
}

#[derive(Default)]
pub struct Uninstaller {
    pub phase: Phase,
    pub programs: Vec<Program>,
    pub supported: bool,
    /// The program whose page is open, as it was listed.
    pub open: Option<Program>,
    pub step: Step,
    pub leftovers: Vec<ProgramLeftover>,
    pub chosen: HashSet<String>,
    generation: u64,
}

impl Uninstaller {
    /// The programs whose name or maker holds `query`.
    pub fn visible(&self, query: &str) -> Vec<&Program> {
        let query = query.trim().to_lowercase();
        self.programs
            .iter()
            .filter(|p| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.publisher
                        .as_deref()
                        .is_some_and(|m| m.to_lowercase().contains(&query))
            })
            .collect()
    }

    /// Something is running for the open program.
    pub fn busy(&self) -> bool {
        matches!(self.step, Step::Removing | Step::Searching)
    }

    /// The leftovers ticked to go. Ones that need an administrator are only shown.
    pub fn plan(&self) -> CleanPlan {
        let targets = self
            .leftovers
            .iter()
            .filter(|l| l.removable && self.chosen.contains(&l.path))
            .map(|l| {
                let target = TrashTarget {
                    path: l.path.clone(),
                    ..TrashTarget::default()
                };
                (target, l.size)
            })
            .collect();
        CleanPlan {
            targets,
            volumes: Vec::new(),
            admin: Vec::new(),
        }
    }

    /// Takes what was cleaned off the leftovers.
    pub fn forget(&mut self, done: &HashSet<&String>) {
        self.leftovers.retain(|l| !done.contains(&l.path));
        self.chosen.retain(|p| !done.contains(p));
    }

    /// Shows the leftovers found, with only the sure ones ticked.
    fn show_leftovers(&mut self, leftovers: Vec<ProgramLeftover>) {
        self.chosen = leftovers
            .iter()
            .filter(|l| l.sure && l.removable)
            .map(|l| l.path.clone())
            .collect();
        self.leftovers = leftovers;
        self.step = Step::Leftovers;
    }
}

/// What the page says next, after the uninstaller ended.
pub fn step_after(result: &UninstallResult) -> Step {
    match result.outcome {
        UninstallOutcome::Finished if result.still_installed => Step::StillInstalled,
        UninstallOutcome::Finished | UninstallOutcome::NotFound => Step::Searching,
        UninstallOutcome::Cancelled => Step::Cancelled,
        UninstallOutcome::Failed => Step::Failed {
            command: result.command.clone(),
        },
        UninstallOutcome::Terminal | UninstallOutcome::Settings => Step::Elsewhere {
            command: result.command.clone(),
        },
    }
}

/// The removal asks first: it starts an uninstaller or moves files. Finding a package's
/// command changes nothing, so it doesn't.
pub fn asks_first(program: &Program) -> bool {
    matches!(program.removal, Removal::Uninstaller | Removal::Files)
}

impl Root {
    /// Lists the programs again, off the UI thread.
    pub fn load_programs(&mut self, cx: &mut Context<Self>) {
        self.uninstaller.generation += 1;
        let generation = self.uninstaller.generation;
        if self.uninstaller.programs.is_empty() {
            self.uninstaller.phase = Phase::Loading;
        }
        self.run(
            cx,
            move |_| list_programs(&ProgramsRequest::default()),
            |_, _, _| {},
            move |this, result, cx| {
                if this.uninstaller.generation != generation {
                    return;
                }
                match result {
                    Some(result) => {
                        let icons = result
                            .programs
                            .iter()
                            .filter_map(|p| p.icon.clone())
                            .collect();
                        this.uninstaller.programs = result.programs;
                        this.uninstaller.supported = result.supported;
                        this.uninstaller.phase = Phase::Loaded;
                        this.load_icons(icons, cx);
                    }
                    None => this.uninstaller.phase = Phase::Failed,
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Opens a program's page.
    pub fn open_program(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.uninstaller.busy() {
            return;
        }
        self.uninstaller.open = self
            .uninstaller
            .programs
            .iter()
            .find(|p| p.id == id)
            .cloned();
        self.uninstaller.step = Step::Ready;
        self.uninstaller.leftovers.clear();
        self.uninstaller.chosen.clear();
        cx.notify();
    }

    /// Back to the list.
    pub fn close_program(&mut self, cx: &mut Context<Self>) {
        if self.uninstaller.busy() {
            return;
        }
        self.uninstaller.open = None;
        self.uninstaller.step = Step::Ready;
        self.uninstaller.leftovers.clear();
        self.uninstaller.chosen.clear();
        cx.notify();
    }

    /// The "Uninstall" button: opens Windows' Settings for programs left to it, asks first
    /// for the ones AllClean removes, and goes straight on for a package's command.
    pub fn start_uninstall(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let Some(program) = self.uninstaller.open.clone() else {
            return;
        };
        if self.uninstaller.busy() {
            return;
        }
        match program.removal {
            Removal::Settings => {
                cx.open_url(WINDOWS_APPS_PAGE);
                self.uninstaller.step = Step::Elsewhere { command: None };
                cx.notify();
            }
            _ if asks_first(&program) => {
                self.ask_confirm(crate::app::Confirm::Uninstall, window, cx)
            }
            _ => self.uninstall_open(cx),
        }
    }

    /// Removes the open program the way it was installed, then looks for its leftovers.
    pub fn uninstall_open(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.uninstaller.open.clone() else {
            return;
        };
        if self.uninstaller.busy() {
            return;
        }
        self.uninstaller.step = Step::Removing;
        let request = UninstallRequest {
            id: program.id.clone(),
            permanent: self.settings.cleanup_mode.is_permanent(),
            rules: self.settings.engine_rules(),
            ..UninstallRequest::default()
        };
        let id = program.id.clone();
        self.run(
            cx,
            move |_| uninstall_program(&request),
            |_, _, _| {},
            move |this, result, cx| {
                if this.uninstaller.open.as_ref().map(|p| &p.id) != Some(&id) {
                    return;
                }
                let step = match &result {
                    Some(result) => step_after(result),
                    None => Step::Failed { command: None },
                };
                this.uninstaller.step = step.clone();
                if step == Step::Searching {
                    this.uninstaller.step = Step::Ready;
                    this.search_leftovers(cx);
                }
                this.load_programs(cx);
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Looks for what the open program left behind. Nothing is offered while it is still
    /// installed.
    pub fn search_leftovers(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.uninstaller.open.clone() else {
            return;
        };
        if self.uninstaller.busy() {
            return;
        }
        self.uninstaller.step = Step::Searching;
        let request = LeftoversRequest {
            program: Some(program.clone()),
            rules: self.settings.engine_rules(),
            ..LeftoversRequest::default()
        };
        let id = program.id;
        self.run(
            cx,
            move |_| program_leftovers(&request),
            |_, _, _| {},
            move |this, result, cx| {
                if this.uninstaller.open.as_ref().map(|p| &p.id) != Some(&id) {
                    return;
                }
                match result {
                    Some(result) if result.still_installed => {
                        this.uninstaller.step = Step::StillInstalled;
                    }
                    Some(result) => this.uninstaller.show_leftovers(result.leftovers),
                    None => this.uninstaller.step = Step::Failed { command: None },
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub fn set_leftover_chosen(&mut self, path: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.uninstaller.chosen.insert(path.to_string());
        } else {
            self.uninstaller.chosen.remove(path);
        }
        cx.notify();
    }

    /// Puts a terminal command on the clipboard.
    pub fn copy_command(&mut self, command: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(command.to_string()));
        self.show_toast(
            tr("Comando copiado.", "Command copied.", "Comando copiado."),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allclean_engine::programs::{LeftoverPlace, ProgramKind, ProgramScope};

    fn program(name: &str, publisher: Option<&str>, removal: Removal) -> Program {
        Program {
            id: name.into(),
            name: name.into(),
            publisher: publisher.map(str::to_string),
            version: None,
            size: 0,
            icon: None,
            kind: ProgramKind::Windows,
            scope: ProgramScope::User,
            location: None,
            launcher: None,
            package_id: None,
            removal,
        }
    }

    fn leftover(path: &str, sure: bool, removable: bool) -> ProgramLeftover {
        ProgramLeftover {
            path: path.into(),
            size: 10,
            place: LeftoverPlace::Data,
            sure,
            removable,
        }
    }

    #[test]
    fn search_looks_at_the_name_and_the_maker() {
        let uninstaller = Uninstaller {
            programs: vec![
                program("Obsidian", Some("Dynalist Inc."), Removal::Uninstaller),
                program("7-Zip", Some("Igor Pavlov"), Removal::Uninstaller),
            ],
            ..Uninstaller::default()
        };
        assert_eq!(uninstaller.visible("").len(), 2);
        assert_eq!(uninstaller.visible("dyna")[0].name, "Obsidian");
        assert_eq!(uninstaller.visible(" ZIP ")[0].name, "7-Zip");
        assert!(uninstaller.visible("nothing").is_empty());
    }

    #[test]
    fn only_sure_removable_leftovers_start_ticked_and_go() {
        let mut uninstaller = Uninstaller::default();
        uninstaller.show_leftovers(vec![
            leftover("/sure", true, true),
            leftover("/by-name", false, true),
            leftover("/admin", true, false),
        ]);
        assert_eq!(uninstaller.step, Step::Leftovers);
        assert_eq!(uninstaller.chosen, HashSet::from(["/sure".to_string()]));
        // Even ticked by hand, what needs an administrator never goes from here.
        uninstaller.chosen.insert("/admin".into());
        uninstaller.chosen.insert("/by-name".into());
        let mut planned: Vec<String> = uninstaller
            .plan()
            .targets
            .into_iter()
            .map(|(t, _)| t.path)
            .collect();
        planned.sort();
        assert_eq!(planned, vec!["/by-name", "/sure"]);
        let gone = "/sure".to_string();
        uninstaller.forget(&HashSet::from([&gone]));
        assert_eq!(uninstaller.leftovers.len(), 2);
        assert!(!uninstaller.chosen.contains("/sure"));
    }

    #[test]
    fn the_next_step_follows_the_uninstallers_end() {
        let result = |outcome, still_installed| UninstallResult {
            outcome,
            still_installed,
            command: Some("sudo apt remove x".into()),
            exit_code: None,
        };
        assert_eq!(
            step_after(&result(UninstallOutcome::Finished, false)),
            Step::Searching
        );
        assert_eq!(
            step_after(&result(UninstallOutcome::Finished, true)),
            Step::StillInstalled
        );
        assert_eq!(
            step_after(&result(UninstallOutcome::Terminal, true)),
            Step::Elsewhere {
                command: Some("sudo apt remove x".into())
            }
        );
        assert_eq!(
            step_after(&result(UninstallOutcome::Cancelled, true)),
            Step::Cancelled
        );
    }

    #[test]
    fn only_real_removals_ask_first() {
        assert!(asks_first(&program("a", None, Removal::Uninstaller)));
        assert!(asks_first(&program("a", None, Removal::Files)));
        assert!(!asks_first(&program("a", None, Removal::Terminal)));
        assert!(!asks_first(&program("a", None, Removal::Settings)));
    }
}
