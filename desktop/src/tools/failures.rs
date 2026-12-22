//! What a cleanup left where it was, and why, for the "See details" list the toast offers.
//! The toast itself stays long enough to read, and longer when it has buttons.

use std::path::Path;
use std::time::Duration;

use allclean_engine::{FailReason, TrashResult};

use crate::i18n::tr;

/// About 15 characters a second, the same pace as the Mac app.
const READING_CHARS_PER_SECOND: f32 = 15.0;
const SHORTEST: f32 = 4.0;
/// A toast with a button stays at least this long, so there's time to reach it.
const SHORTEST_WITH_BUTTON: f32 = 8.0;
/// Also how long a toast with two buttons or more stays at least, so there's time to choose.
const LONGEST: f32 = 12.0;

/// One item that stayed, with the engine's reason when it gave one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub path: String,
    pub reason: Option<FailReason>,
}

impl Failure {
    /// The file or folder name, as the list shows it in bold.
    pub fn name(&self) -> String {
        Path::new(&self.path)
            .file_name()
            .map_or_else(|| self.path.clone(), |n| n.to_string_lossy().into_owned())
    }
}

/// Every path a cleanup left, in the order the engine reported them: those the system
/// refused first, then those AllClean held back. Paths already gone are not failures.
pub fn of(result: &TrashResult) -> Vec<Failure> {
    result
        .failed
        .iter()
        .chain(&result.refused)
        .map(|path| Failure {
            path: path.clone(),
            reason: result.reasons.get(path).copied(),
        })
        .collect()
}

/// Why an item stayed, in a short sentence.
pub fn reason_text(reason: Option<FailReason>) -> String {
    match reason {
        Some(FailReason::InUse) => tr(
            "Está em uso por outro programa.",
            "Another program is using it.",
            "Otro programa lo está usando.",
        ),
        Some(FailReason::NoPermission) => tr(
            "O sistema não deu permissão para remover.",
            "The system didn't allow removing it.",
            "El sistema no dio permiso para quitarlo.",
        ),
        Some(FailReason::Protected) => tr(
            "Está em Nunca apagar.",
            "It's in Never delete.",
            "Está en Nunca borrar.",
        ),
        Some(FailReason::OutsidePlaces) => tr(
            "Fica fora dos lugares que o AllClean limpa.",
            "It's outside the places AllClean cleans.",
            "Está fuera de los lugares que AllClean limpia.",
        ),
        Some(FailReason::WorktreeChanged) => tr(
            "A worktree recebeu mudanças depois da análise ou está travada.",
            "The worktree got changes after the scan, or it's locked.",
            "El worktree recibió cambios después del análisis o está bloqueado.",
        ),
        Some(FailReason::KeptCopyGone) => tr(
            "A cópia que ia ficar não está mais lá, então esta ficou.",
            "The copy to keep is gone, so this one stayed.",
            "La copia que iba a quedarse ya no está, así que esta se quedó.",
        ),
        Some(FailReason::Other) | None => tr(
            "O sistema recusou sem dizer o motivo.",
            "The system refused without saying why.",
            "El sistema lo rechazó sin decir por qué.",
        ),
    }
}

/// How long a toast stays: long enough to read it, between 4 and 12 seconds, at least 8
/// with one button and the full 12 with two or more.
pub fn toast_time(message: &str, buttons: usize) -> Duration {
    let reading = message.chars().count() as f32 / READING_CHARS_PER_SECOND;
    let shortest = match buttons {
        0 => SHORTEST,
        1 => SHORTEST_WITH_BUTTON,
        _ => LONGEST,
    };
    Duration::from_secs_f32(reading.clamp(shortest, LONGEST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_hold_what_stayed_with_its_reason() {
        let mut result = TrashResult {
            done: vec!["/a/done".into()],
            failed: vec!["/a/busy.log".into()],
            refused: vec!["/a/kept".into(), "/a/odd".into()],
            missing: vec!["/a/gone".into()],
            ..TrashResult::default()
        };
        result
            .reasons
            .insert("/a/busy.log".into(), FailReason::InUse);
        result
            .reasons
            .insert("/a/kept".into(), FailReason::Protected);
        let failures = of(&result);
        let paths: Vec<&str> = failures.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["/a/busy.log", "/a/kept", "/a/odd"]);
        assert_eq!(failures[0].reason, Some(FailReason::InUse));
        assert_eq!(failures[1].reason, Some(FailReason::Protected));
        assert_eq!(failures[2].reason, None);
        assert_eq!(failures[0].name(), "busy.log");
    }

    #[test]
    fn a_long_toast_stays_long_enough_to_read() {
        assert_eq!(toast_time("Pronto.", 0), Duration::from_secs(4));
        assert_eq!(toast_time("Pronto.", 1), Duration::from_secs(8));
        // "Empty from the Trash" and "Undo" get the most time to choose.
        assert_eq!(toast_time("Pronto.", 2), Duration::from_secs(12));
        let long = "x".repeat(150);
        assert_eq!(toast_time(&long, 0), Duration::from_secs(10));
        assert_eq!(toast_time(&"x".repeat(400), 1), Duration::from_secs(12));
    }
}
