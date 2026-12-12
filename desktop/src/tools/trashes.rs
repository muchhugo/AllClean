//! The trash bins tool: every Trash (Recycle Bin on Windows) with what it holds, and
//! emptying the ones the person chose. Emptying deletes for good.

use std::collections::HashSet;

use allclean_engine::trashes::{
    EmptyTrashesRequest, TrashBin, TrashesRequest, empty_trashes, list_trashes,
};
use gpui::Context;

use crate::app::{Phase, Root};
use crate::i18n::{self, tr};

#[derive(Default)]
pub struct Trashes {
    pub phase: Phase,
    pub bins: Vec<TrashBin>,
    /// Ids of the bins chosen to be emptied.
    pub selected: HashSet<String>,
    pub emptying: bool,
    generation: u64,
}

impl Trashes {
    /// The chosen bins that hold something.
    pub fn chosen(&self) -> impl Iterator<Item = &TrashBin> {
        self.bins
            .iter()
            .filter(|b| b.items > 0 && self.selected.contains(&b.id))
    }

    /// How many bins, things inside them and bytes are chosen.
    pub fn chosen_total(&self) -> (usize, u64, u64) {
        self.chosen().fold((0, 0, 0), |(n, items, size), b| {
            (n + 1, items + b.items, size + b.size)
        })
    }

    /// Everything in every bin, for the sidebar. Nothing until the bins were read.
    pub fn total(&self) -> u64 {
        self.bins.iter().map(|b| b.size).sum()
    }
}

impl Root {
    /// Reads the bins again, off the UI thread.
    pub fn load_trashes(&mut self, cx: &mut Context<Self>) {
        self.trashes.generation += 1;
        let generation = self.trashes.generation;
        if self.trashes.bins.is_empty() {
            self.trashes.phase = Phase::Loading;
        }
        let request = TrashesRequest {
            lang: i18n::lang(),
            ..TrashesRequest::default()
        };
        self.run(
            cx,
            move |_| list_trashes(&request),
            |_, _, _| {},
            move |this, result, cx| {
                if this.trashes.generation != generation {
                    return;
                }
                match result {
                    Some(result) => {
                        let ids: HashSet<&String> = result.trashes.iter().map(|b| &b.id).collect();
                        this.trashes.selected.retain(|id| ids.contains(id));
                        this.trashes.bins = result.trashes;
                        this.trashes.phase = Phase::Loaded;
                    }
                    None => this.trashes.phase = Phase::Failed,
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    pub fn set_trash_selected(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.trashes.selected.insert(id.to_string());
        } else {
            self.trashes.selected.remove(id);
        }
        cx.notify();
    }

    /// Empties the chosen bins for good. Only called after the person confirmed.
    pub(crate) fn empty_chosen_trashes(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.trashes.chosen().map(|b| b.id.clone()).collect();
        if ids.is_empty() || self.trashes.emptying {
            return;
        }
        self.trashes.emptying = true;
        let request = EmptyTrashesRequest {
            ids,
            lang: i18n::lang(),
            ..EmptyTrashesRequest::default()
        };
        self.run(
            cx,
            move |_| empty_trashes(&request),
            |_, _, _| {},
            |this, result, cx| {
                this.trashes.emptying = false;
                let message = match result {
                    Some(result) => {
                        this.trashes
                            .selected
                            .retain(|id| !result.emptied.contains(id));
                        emptied_message(result.freed_bytes, result.failed.len())
                    }
                    None => emptied_message(0, 1),
                };
                this.show_toast(message, cx);
                this.load_trashes(cx);
                this.after_change(cx);
            },
        );
        cx.notify();
    }
}

/// The toast after emptying: what was freed, and how many bins kept something.
fn emptied_message(freed: u64, failed: usize) -> String {
    let size = i18n::bytes(freed);
    let mut message = tr(
        &format!("{size} liberados."),
        &format!("{size} freed."),
        &format!("Se liberaron {size}."),
    );
    if failed > 0 {
        message.push(' ');
        message.push_str(&tr(
            "Uma parte não pôde ser apagada.",
            "Some of it couldn't be deleted.",
            "Una parte no se pudo borrar.",
        ));
    }
    message
}

#[cfg(test)]
mod tests {
    use super::*;
    use allclean_engine::trashes::TrashKind;

    fn bin(id: &str, items: u64, size: u64) -> TrashBin {
        TrashBin {
            id: id.into(),
            name: id.into(),
            kind: TrashKind::Home,
            path: id.into(),
            volume: None,
            size,
            items,
            needs_full_disk_access: false,
        }
    }

    #[test]
    fn empty_bins_are_never_chosen() {
        let trashes = Trashes {
            bins: vec![bin("a", 3, 30), bin("b", 0, 0)],
            selected: ["a", "b"].iter().map(|s| s.to_string()).collect(),
            ..Trashes::default()
        };
        assert_eq!(trashes.chosen_total(), (1, 3, 30));
    }

    #[test]
    fn the_message_says_when_something_stayed() {
        assert!(emptied_message(1, 1) != emptied_message(1, 0));
    }
}
