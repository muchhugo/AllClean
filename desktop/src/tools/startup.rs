//! The startup apps tool: what opens by itself when the person signs in, and turning one
//! on or off. Nothing is deleted here, and turning an item off can always be undone.

use std::collections::HashSet;

use allclean_engine::startup::{
    SetStartupRequest, StartupItem, StartupRequest, StartupScope, list_startup, set_startup,
};
use gpui::Context;

use crate::app::{Phase, Root};
use crate::i18n::{self, tr};

#[derive(Default)]
pub struct Startup {
    pub phase: Phase,
    pub items: Vec<StartupItem>,
    /// The system can list its startup apps.
    pub supported: bool,
    /// Ids of the items being turned on or off right now.
    pub changing: HashSet<String>,
    generation: u64,
}

impl Startup {
    /// The items for one scope, as listed.
    pub fn in_scope(&self, scope: StartupScope) -> Vec<&StartupItem> {
        self.items.iter().filter(|i| i.scope == scope).collect()
    }
}

/// The person can turn this item on or off from here.
pub fn can_switch(item: &StartupItem) -> bool {
    item.can_change && !item.needs_admin
}

impl Root {
    /// Lists the startup apps again, off the UI thread.
    pub fn load_startup(&mut self, cx: &mut Context<Self>) {
        self.startup.generation += 1;
        let generation = self.startup.generation;
        if self.startup.items.is_empty() {
            self.startup.phase = Phase::Loading;
        }
        let request = StartupRequest {
            lang: i18n::lang(),
            ..StartupRequest::default()
        };
        self.run(
            cx,
            move |_| list_startup(&request),
            |_, _, _| {},
            move |this, result, cx| {
                if this.startup.generation != generation {
                    return;
                }
                match result {
                    Some(result) => {
                        let icons = result
                            .items
                            .iter()
                            .filter_map(|i| i.app_icon.clone())
                            .collect();
                        this.startup.items = result.items;
                        this.startup.supported = result.supported;
                        this.startup.phase = Phase::Loaded;
                        this.load_icons(icons, cx);
                    }
                    None => this.startup.phase = Phase::Failed,
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Turns one item on or off, then lists everything again to show what is true now.
    pub fn set_startup_enabled(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        if !self.startup.changing.insert(id.to_string()) {
            return;
        }
        let name = self
            .startup
            .items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.name.clone())
            .unwrap_or_default();
        let request = SetStartupRequest {
            id: id.to_string(),
            enabled,
            lang: i18n::lang(),
            ..SetStartupRequest::default()
        };
        let id = id.to_string();
        self.run(
            cx,
            move |_| set_startup(&request),
            |_, _, _| {},
            move |this, result, cx| {
                this.startup.changing.remove(&id);
                if let Some(item) = result.as_ref().and_then(|r| r.item.clone())
                    && let Some(slot) = this.startup.items.iter_mut().find(|i| i.id == id)
                {
                    *slot = item;
                }
                let failed = match &result {
                    Some(result) if result.needs_admin => Some(admin_message(&name)),
                    Some(result) if result.error.is_some() => Some(failed_message(&name)),
                    Some(_) => None,
                    None => Some(failed_message(&name)),
                };
                if let Some(message) = failed {
                    this.show_toast(message, cx);
                }
                this.load_startup(cx);
            },
        );
        cx.notify();
    }
}

fn admin_message(name: &str) -> String {
    tr(
        &format!("Só um administrador pode mudar {name}."),
        &format!("Only an administrator can change {name}."),
        &format!("Solo un administrador puede cambiar {name}."),
    )
}

fn failed_message(name: &str) -> String {
    tr(
        &format!("Não deu para mudar {name}."),
        &format!("{name} couldn't be changed."),
        &format!("No se pudo cambiar {name}."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use allclean_engine::startup::StartupKind;

    fn item(id: &str, scope: StartupScope, can_change: bool, needs_admin: bool) -> StartupItem {
        StartupItem {
            id: id.into(),
            name: id.into(),
            kind: StartupKind::Autostart,
            scope,
            location: id.into(),
            program: None,
            program_missing: false,
            app: None,
            app_icon: None,
            enabled: true,
            can_change,
            needs_admin,
        }
    }

    #[test]
    fn items_are_split_by_scope() {
        let startup = Startup {
            items: vec![
                item("a", StartupScope::User, true, false),
                item("b", StartupScope::System, false, false),
                item("c", StartupScope::User, true, false),
            ],
            ..Startup::default()
        };
        assert_eq!(startup.in_scope(StartupScope::User).len(), 2);
        assert_eq!(startup.in_scope(StartupScope::System).len(), 1);
    }

    #[test]
    fn only_changeable_items_without_admin_can_be_switched() {
        assert!(can_switch(&item("a", StartupScope::User, true, false)));
        assert!(!can_switch(&item("b", StartupScope::User, false, false)));
        assert!(!can_switch(&item("c", StartupScope::System, true, true)));
    }
}
