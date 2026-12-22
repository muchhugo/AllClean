//! The two buttons on the toast after a cleanup to the Trash: empty from the Trash only
//! what that cleanup moved there, or put it all back. The engine keeps the list and only
//! ever touches those items.

use allclean_engine::receipts::{Receipt, ReceiptOutcome};
use allclean_engine::{empty_from_trash, put_back};
use gpui::Context;

use crate::app::{Root, trash_name};
use crate::i18n::{self, tr};

/// What the toast after a cleanup can still do with what went to the Trash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanupReceipt {
    pub receipt: Receipt,
    /// The space those items take, freed once they leave the Trash.
    pub bytes: u64,
}

impl Root {
    /// Empties from the Trash only what the cleanup behind the toast moved there.
    pub fn empty_receipt(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = self.toast_receipt.take() else {
            return;
        };
        let id = kept.receipt.id;
        self.run(
            cx,
            move |_| empty_from_trash(id),
            |_, _, _| {},
            move |this, outcome, cx| {
                let message =
                    outcome.map_or_else(failed_message, |o| emptied_message(&o, kept.bytes));
                this.show_toast(message, cx);
                this.load_trashes(cx);
                this.after_change(cx);
            },
        );
        cx.notify();
    }

    /// Puts what the cleanup behind the toast moved to the Trash back where it was.
    pub fn put_back_receipt(&mut self, cx: &mut Context<Self>) {
        let Some(kept) = self.toast_receipt.take() else {
            return;
        };
        let id = kept.receipt.id;
        self.run(
            cx,
            move |_| put_back(id),
            |_, _, _| {},
            move |this, outcome, cx| {
                let message = outcome.map_or_else(failed_message, |o| put_back_message(&o));
                this.show_toast(message, cx);
                this.load_trashes(cx);
                this.after_change(cx);
            },
        );
        cx.notify();
    }
}

fn failed_message() -> String {
    tr(
        "Não deu para mexer na Lixeira agora.",
        &format!(
            "The {} couldn't be changed right now.",
            crate::app::trash_name_en()
        ),
        &format!(
            "No se pudo cambiar la {} ahora.",
            crate::app::trash_name_es()
        ),
    )
}

/// The toast after "Empty from the Trash": what went, and that nothing else was touched.
pub fn emptied_message(outcome: &ReceiptOutcome, bytes: u64) -> String {
    let trash = trash_name();
    let mut message = if outcome.done.is_empty() {
        tr(
            &format!("Esses itens já não estavam na {trash}."),
            &format!("Those items were no longer in the {trash}."),
            &format!("Esos elementos ya no estaban en la {trash}."),
        )
    } else {
        let size = i18n::bytes(bytes);
        tr(
            &format!("Pronto, ≈ {size} liberados. O resto da {trash} ficou como estava."),
            &format!("Done, ≈ {size} freed. Everything else in the {trash} stayed."),
            &format!("Listo, ≈ {size} liberados. El resto de la {trash} quedó igual."),
        )
    };
    push_still_in_trash(&mut message, outcome.failed.len());
    message
}

/// The toast after "Undo": what went back, and what stayed in the Trash.
pub fn put_back_message(outcome: &ReceiptOutcome) -> String {
    let back = outcome.done.len();
    let mut message = if back == 0 {
        tr(
            "Nada voltou para o lugar.",
            "Nothing went back.",
            "Nada volvió a su lugar.",
        )
    } else {
        let what = i18n::count(
            back,
            ("item voltou", "itens voltaram"),
            ("item went", "items went"),
            ("elemento volvió", "elementos volvieron"),
        );
        tr(
            &format!("{what} para o lugar. Analise de novo para vê-los na lista."),
            &format!("{what} back. Scan again to see them on the list."),
            &format!("{what} a su lugar. Analiza de nuevo para verlos en la lista."),
        )
    };
    if !outcome.failed.is_empty() {
        message.push(' ');
        message.push_str(&tr(
            "Os que já têm outro com o mesmo nome no lugar ficaram na Lixeira.",
            &format!(
                "Those whose place now holds something with the same name stayed in the {}.",
                crate::app::trash_name_en()
            ),
            &format!(
                "Los que ya tienen otro con el mismo nombre en su lugar se quedaron en la {}.",
                crate::app::trash_name_es()
            ),
        ));
    }
    message
}

fn push_still_in_trash(message: &mut String, left: usize) {
    if left == 0 {
        return;
    }
    let trash = trash_name();
    let what = i18n::count(
        left,
        ("item continua", "itens continuam"),
        ("item is", "items are"),
        ("elemento sigue", "elementos siguen"),
    );
    message.push(' ');
    message.push_str(&tr(
        &format!("{what} na {trash}."),
        &format!("{what} still in the {trash}."),
        &format!("{what} en la {trash}."),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(done: usize, failed: usize) -> ReceiptOutcome {
        ReceiptOutcome {
            done: vec!["a".into(); done],
            failed: vec!["b".into(); failed],
            gone: Vec::new(),
        }
    }

    // Other tests change the language, so these only check what every language shares.

    #[test]
    fn emptying_says_what_was_freed_and_what_stayed() {
        let size = i18n::bytes(2_000_000);
        let all = emptied_message(&outcome(2, 0), 2_000_000);
        assert!(all.contains(&size), "{all}");
        let some = emptied_message(&outcome(1, 1), 2_000_000);
        assert!(some.starts_with(&all) && some.len() > all.len(), "{some}");
        assert!(some.contains(" 1 "), "{some}");
        let none = emptied_message(&outcome(0, 0), 2_000_000);
        assert!(!none.contains(&size), "{none}");
    }

    #[test]
    fn putting_back_says_how_many_went_back() {
        assert!(put_back_message(&outcome(3, 0)).starts_with("3 "));
        let partly = put_back_message(&outcome(1, 1));
        assert!(partly.starts_with("1 ") && partly.len() > put_back_message(&outcome(1, 0)).len());
        assert!(!put_back_message(&outcome(0, 0)).starts_with('0'));
    }
}
