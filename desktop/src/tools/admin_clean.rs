//! System places only an administrator can clean (Windows Update downloads, Windows' own
//! temporary folder, crash dumps, the journal and the package caches on Linux). They can be
//! chosen like any item; the clean then asks the system for the administrator password
//! once, and the engine's helper cleans them for good. Cancelling the prompt cleans nothing.

use allclean_engine::elevated::{self, ElevationError, Outcome, SystemElevator};
use allclean_engine::{Item, Rule, TrashResult};

use crate::app::clean_message;
use crate::i18n::{self, tr};

/// True when the item is shown with a lock but a clean as administrator can take it.
pub fn needs_password(item: &Item) -> bool {
    item.read_only && !cfg!(target_os = "macos") && elevated::is_admin_place(&item.path)
}

/// True when the item can be chosen for a clean, with or without a password.
pub fn can_be_chosen(item: &Item) -> bool {
    !item.read_only || needs_password(item)
}

/// How the part that needs an administrator went.
#[derive(Debug, PartialEq, Eq)]
pub enum AdminRun {
    /// Nothing in the clean needed one.
    NotNeeded,
    Done(Outcome),
    Stopped(ElevationError),
}

impl AdminRun {
    /// The person closed the prompt: the whole clean stops there.
    pub fn was_cancelled(&self) -> bool {
        matches!(self, AdminRun::Stopped(ElevationError::Cancelled))
    }
}

/// Cleans `paths` as administrator, with one password prompt. Runs on a worker thread:
/// it waits for the person to answer the prompt.
pub fn run(paths: &[String], rules: &[Rule]) -> AdminRun {
    if paths.is_empty() {
        return AdminRun::NotNeeded;
    }
    let Some(elevator) = SystemElevator::for_this_program() else {
        return AdminRun::Stopped(ElevationError::Unavailable);
    };
    match elevated::clean(paths, rules, &elevator) {
        Ok(outcome) => AdminRun::Done(outcome),
        Err(error) => AdminRun::Stopped(error),
    }
}

/// Adds what the administrator part did to the clean's result, so the toast counts it.
pub fn merge(result: &mut TrashResult, run: &AdminRun, paths: &[String]) {
    match run {
        AdminRun::NotNeeded => {}
        AdminRun::Done(outcome) => {
            result.done.extend(outcome.done.iter().cloned());
            result.failed.extend(outcome.failed.iter().cloned());
            result.refused.extend(outcome.refused.iter().cloned());
            for (path, bytes) in &outcome.freed {
                result.swept_bytes.insert(path.clone(), *bytes);
            }
        }
        // Not cleaned: they stay on the list.
        AdminRun::Stopped(_) => result.failed.extend(paths.iter().cloned()),
    }
}

/// What a clean did, counted over everything it was asked to clean.
#[derive(Clone, Copy, Debug)]
pub struct Totals {
    pub freed: u64,
    /// Items that stayed: failed or refused.
    pub left: usize,
    pub done: usize,
    pub missing: usize,
}

/// The toast after a clean. System items cleaned as administrator went for good, so when
/// the rest went to the Trash the two are said apart. `only_admin` is true when nothing
/// else was chosen.
pub fn clean_toast(totals: Totals, permanent: bool, run: &AdminRun, only_admin: bool) -> String {
    let Totals {
        freed,
        left,
        done,
        missing,
    } = totals;
    let (admin_done, admin_freed) = match run {
        AdminRun::Done(outcome) => (outcome.done.len(), outcome.freed.values().sum::<u64>()),
        _ => (0, 0),
    };
    let own_done = done.saturating_sub(admin_done);
    let mut message = if permanent || only_admin || admin_done == 0 {
        clean_message(freed, left, permanent || only_admin, done, missing)
    } else if own_done == 0 {
        clean_message(admin_freed, left, true, admin_done, missing)
    } else {
        let mut message = clean_message(
            freed.saturating_sub(admin_freed),
            left,
            false,
            own_done,
            missing,
        );
        message.push(' ');
        message.push_str(&deleted_note(admin_freed));
        message
    };
    if let Some(note) = note(run) {
        message.push(' ');
        message.push_str(&note);
    }
    message
}

fn deleted_note(bytes: u64) -> String {
    let size = i18n::bytes(bytes);
    tr(
        &format!("Mais ≈ {size} de itens do sistema foram apagados para sempre."),
        &format!("Another ≈ {size} of system items was deleted for good."),
        &format!("Otros ≈ {size} de elementos del sistema se borraron para siempre."),
    )
}

/// The toast when the person closed the password prompt.
pub fn cancelled_message() -> String {
    tr(
        "Nada foi limpo: o pedido de senha de administrador foi cancelado.",
        "Nothing was cleaned: the administrator password prompt was cancelled.",
        "No se limpió nada: se canceló la solicitud de contraseña de administrador.",
    )
}

/// One more sentence for the toast, when the administrator part fell short.
pub fn note(run: &AdminRun) -> Option<String> {
    match run {
        AdminRun::Stopped(ElevationError::Unavailable) => Some(tr(
            "Este computador não conseguiu pedir a senha de administrador, então os itens do sistema ficaram.",
            "This computer couldn't ask for the administrator password, so the system items stayed.",
            "Este equipo no pudo pedir la contraseña de administrador, así que los elementos del sistema se quedaron.",
        )),
        AdminRun::Stopped(ElevationError::Failed) => Some(tr(
            "A limpeza como administrador não terminou, então os itens do sistema ficaram.",
            "The clean as administrator didn't finish, so the system items stayed.",
            "La limpieza como administrador no terminó, así que los elementos del sistema se quedaron.",
        )),
        AdminRun::Done(outcome) if outcome.update_service_busy => Some(tr(
            "Os downloads do Windows Update ficaram, porque o serviço de atualização não parou.",
            "Windows Update downloads stayed, because the update service didn't stop.",
            "Las descargas de Windows Update se quedaron, porque el servicio de actualización no se detuvo.",
        )),
        _ => None,
    }
}

/// The sentence the confirmation adds when `count` chosen items need a password. When they
/// are all that was chosen, the question already says they go for good.
pub fn confirm_note(count: usize, only_these: bool) -> String {
    if only_these {
        return tr(
            " O computador vai pedir a senha de administrador.",
            " The computer will ask for the administrator password.",
            " El equipo pedirá la contraseña de administrador.",
        );
    }
    if count == 1 {
        tr(
            " 1 item do sistema será apagado para sempre, e o computador vai pedir a senha de administrador.",
            " 1 system item will be deleted for good, and the computer will ask for the administrator password.",
            " 1 elemento del sistema se borrará para siempre, y el equipo pedirá la contraseña de administrador.",
        )
    } else {
        tr(
            &format!(
                " {count} itens do sistema serão apagados para sempre, e o computador vai pedir a senha de administrador uma vez."
            ),
            &format!(
                " {count} system items will be deleted for good, and the computer will ask for the administrator password once."
            ),
            &format!(
                " {count} elementos del sistema se borrarán para siempre, y el equipo pedirá la contraseña de administrador una vez."
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allclean_engine::{Category, TagKind};

    fn item(path: &str, read_only: bool) -> Item {
        Item {
            path: path.into(),
            name: "x".into(),
            category: Category::System,
            size: 10,
            modified: None,
            age_days: 0,
            tag: String::new(),
            tag_kind: TagKind::Cache,
            safe_cache: false,
            preselect: false,
            git_repo: None,
            app_icon: None,
            read_only,
            note: None,
            privacy: None,
        }
    }

    #[test]
    fn only_shown_items_on_the_admin_list_need_a_password() {
        // Something only shown that no clean as administrator takes stays locked.
        assert!(!needs_password(&item("/opt/shared/cache", true)));
        assert!(!can_be_chosen(&item("/opt/shared/cache", true)));
        assert!(can_be_chosen(&item("/home/me/.cache/x", false)));
        if cfg!(target_os = "linux") {
            assert!(needs_password(&item("/var/cache/apt/archives", true)));
            assert!(can_be_chosen(&item("/var/log/journal", true)));
            // A place the person can already clean needs no password.
            assert!(!needs_password(&item("/var/tmp", false)));
            assert!(!needs_password(&item(
                "/var/cache/apt/archives/../../../etc",
                true
            )));
        }
    }

    #[test]
    fn what_the_helper_did_counts_in_the_result() {
        let outcome = Outcome {
            done: vec!["/var/cache/dnf".into()],
            freed: [("/var/cache/dnf".to_string(), 500)].into(),
            failed: vec!["/var/log/journal".into()],
            ..Outcome::default()
        };
        let mut result = TrashResult::default();
        let paths = vec!["/var/cache/dnf".to_string(), "/var/log/journal".to_string()];
        merge(&mut result, &AdminRun::Done(outcome), &paths);
        assert_eq!(result.done, ["/var/cache/dnf"]);
        assert_eq!(result.failed, ["/var/log/journal"]);
        let sizes = vec![
            ("/var/cache/dnf".to_string(), 9000),
            ("/var/log/journal".to_string(), 9000),
        ];
        assert_eq!(result.freed_bytes(&sizes), 500);

        let mut stopped = TrashResult::default();
        merge(
            &mut stopped,
            &AdminRun::Stopped(ElevationError::Unavailable),
            &paths,
        );
        assert_eq!(stopped.failed, paths);
        assert!(stopped.done.is_empty());
    }

    #[test]
    fn only_a_closed_prompt_stops_the_whole_clean() {
        assert!(AdminRun::Stopped(ElevationError::Cancelled).was_cancelled());
        assert!(!AdminRun::Stopped(ElevationError::Failed).was_cancelled());
        assert!(!AdminRun::NotNeeded.was_cancelled());
        assert!(note(&AdminRun::Stopped(ElevationError::Unavailable)).is_some());
        assert!(note(&AdminRun::NotNeeded).is_none());
    }

    #[test]
    fn system_items_are_never_said_to_be_in_the_trash() {
        let outcome = Outcome {
            done: vec!["/var/cache/dnf".into()],
            freed: [("/var/cache/dnf".to_string(), 2_000_000)].into(),
            ..Outcome::default()
        };
        let run = AdminRun::Done(outcome);
        let totals = |freed, done| Totals {
            freed,
            left: 0,
            done,
            missing: 0,
        };
        // Only system items, in Trash mode: they were deleted, not moved.
        assert_eq!(
            clean_toast(totals(2_000_000, 1), false, &run, true),
            clean_message(2_000_000, 0, true, 1, 0)
        );
        // With other items: what went to the Trash and what was deleted, apart.
        assert_eq!(
            clean_toast(totals(5_000_000, 2), false, &run, false),
            format!(
                "{} {}",
                clean_message(3_000_000, 0, false, 1, 0),
                deleted_note(2_000_000)
            )
        );
        // The prompt couldn't show: the toast says why the system items stayed.
        let stopped = AdminRun::Stopped(ElevationError::Unavailable);
        assert_eq!(
            clean_toast(totals(5_000_000, 1), false, &stopped, false),
            format!(
                "{} {}",
                clean_message(5_000_000, 0, false, 1, 0),
                note(&stopped).unwrap()
            )
        );
    }

    #[test]
    fn nothing_to_clean_as_administrator_asks_for_nothing() {
        assert_eq!(run(&[], &[]), AdminRun::NotNeeded);
    }
}
