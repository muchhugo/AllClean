//! Windows: scheduled tasks that run when someone signs in, read from
//! `schtasks /query /xml ONE`. The XML element names are the same in every language,
//! unlike the columns of the table schtasks prints. Listed for information only: changing a
//! task may need an administrator, and Task Scheduler is the place for it.

use super::runner::Runner;
use super::{StartupItem, StartupKind, StartupScope, is_missing};

const PREFIX: &str = "task:";

/// One task, as far as the listing needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    /// Its full path in Task Scheduler, like `\Vendor\Updater`.
    pub path: String,
    pub enabled: bool,
    /// The account whose sign-in starts it; None for anyone's sign-in.
    pub user: Option<String>,
    pub command: Option<String>,
}

/// The text inside the first `<tag>…</tag>` in `xml`, with its entities read.
fn element(xml: &str, tag: &str) -> Option<String> {
    Some(unescape(block(xml, tag)?.trim()))
}

/// What is between the first `<tag …>` and its `</tag>`.
fn block<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let mut from = 0;
    let start = loop {
        let at = from + xml[from..].find(&open)?;
        let after = &xml[at + open.len()..];
        // `<Enabled` must not match `<EnabledX`.
        match after.chars().next() {
            Some('>') => break at + open.len() + 1,
            Some(c) if c.is_whitespace() => {
                let close = after.find('>')?;
                if after[..close].ends_with('/') {
                    return Some("");
                }
                break at + open.len() + close + 1;
            }
            Some('/') => return Some(""),
            _ => from = at + open.len(),
        }
    };
    let end = start + xml[start..].find(&format!("</{tag}>"))?;
    Some(&xml[start..end])
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Reads the output of `schtasks /query /xml ONE`: each task follows a comment that names
/// it. Only tasks with a sign-in trigger that is on are kept, and none of Windows' own
/// (under `\Microsoft\`).
pub fn parse(xml: &str) -> Vec<Task> {
    xml.split("<!--")
        .skip(1)
        .filter_map(|chunk| {
            let (name, body) = chunk.split_once("-->")?;
            let path = name.trim();
            if !path.starts_with('\\') || path.to_ascii_lowercase().starts_with(r"\microsoft\") {
                return None;
            }
            let task = block(body, "Task")?;
            let logon = block(task, "LogonTrigger")?;
            if element(logon, "Enabled").is_some_and(|e| e.eq_ignore_ascii_case("false")) {
                return None;
            }
            let settings = block(task, "Settings").unwrap_or("");
            Some(Task {
                path: path.to_string(),
                enabled: !element(settings, "Enabled")
                    .is_some_and(|e| e.eq_ignore_ascii_case("false")),
                user: element(logon, "UserId").filter(|u| !u.is_empty()),
                command: block(task, "Exec")
                    .and_then(|exec| element(exec, "Command"))
                    .map(|c| c.trim_matches('"').to_string())
                    .filter(|c| !c.is_empty()),
            })
        })
        .collect()
}

/// True when `user` (as `DOMAIN\name` or `name`) is the person signed in as `me`.
fn is_me(user: &str, me: &str) -> bool {
    let name = user.rsplit('\\').next().unwrap_or(user);
    !me.is_empty() && name.eq_ignore_ascii_case(me)
}

pub fn to_item(task: &Task, me: &str, icon: Option<String>) -> StartupItem {
    let name = task.path.rsplit('\\').next().unwrap_or(&task.path);
    let mine = task.user.as_deref().is_some_and(|u| is_me(u, me));
    StartupItem {
        id: format!("{PREFIX}{}", task.path),
        name: name.to_string(),
        kind: StartupKind::ScheduledTask,
        scope: if mine {
            StartupScope::User
        } else {
            StartupScope::System
        },
        location: task.path.clone(),
        program_missing: is_missing(task.command.as_deref()),
        program: task.command.clone(),
        app: None,
        app_icon: icon,
        enabled: task.enabled,
        can_change: false,
        needs_admin: false,
    }
}

/// The tasks that run at sign-in. `icon` finds an app's icon by a name.
pub fn items(
    runner: &dyn Runner,
    schtasks: &str,
    me: &str,
    icon: &dyn Fn(&str) -> Option<String>,
) -> Vec<StartupItem> {
    let Ok(xml) = runner.run(schtasks, &["/query", "/xml", "ONE"]) else {
        return Vec::new();
    };
    parse(&xml)
        .iter()
        .map(|task| {
            let name = task.path.rsplit('\\').next().unwrap_or(&task.path);
            to_item(task, me, icon(name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::runner::fake::FakeRunner;
    use super::*;

    const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Tasks>
<!-- \Microsoft\Windows\Defrag\ScheduledDefrag -->
<Task version="1.4" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger></Triggers>
  <Actions Context="Author"><Exec><Command>defrag.exe</Command></Exec></Actions>
</Task>
<!-- \Vendor\Updater -->
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>PC\Ana</UserId>
    </LogonTrigger>
  </Triggers>
  <Settings><Enabled>false</Enabled><Hidden>true</Hidden></Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"C:\Program Files\Vendor &amp; Co\update.exe"</Command>
      <Arguments>/silent</Arguments>
    </Exec>
  </Actions>
</Task>
<!-- \Everyone -->
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger /></Triggers>
  <Settings><Enabled>true</Enabled></Settings>
  <Actions Context="Author"><Exec><Command>C:\Tools\tray.exe</Command></Exec></Actions>
</Task>
<!-- \Nightly -->
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><CalendarTrigger><Enabled>true</Enabled></CalendarTrigger></Triggers>
  <Actions Context="Author"><Exec><Command>backup.exe</Command></Exec></Actions>
</Task>
<!-- \TriggerOff -->
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>false</Enabled></LogonTrigger></Triggers>
  <Actions Context="Author"><Exec><Command>x.exe</Command></Exec></Actions>
</Task>
</Tasks>
"#;

    #[test]
    fn keeps_only_tasks_that_run_at_sign_in() {
        let tasks = parse(XML);
        assert_eq!(
            tasks,
            [
                Task {
                    path: r"\Vendor\Updater".into(),
                    enabled: false,
                    user: Some(r"PC\Ana".into()),
                    command: Some(r"C:\Program Files\Vendor & Co\update.exe".into()),
                },
                Task {
                    path: r"\Everyone".into(),
                    enabled: true,
                    user: None,
                    command: Some(r"C:\Tools\tray.exe".into()),
                },
            ]
        );
    }

    #[test]
    fn tasks_are_listed_for_information_only() {
        let runner = FakeRunner::default().answer("schtasks.exe /query /xml ONE", Ok(XML));
        let items = items(&runner, "schtasks.exe", "ana", &|_| None);
        assert_eq!(items.len(), 2);
        let updater = &items[0];
        assert_eq!(updater.id, r"task:\Vendor\Updater");
        assert_eq!(updater.name, "Updater");
        assert_eq!(updater.kind, StartupKind::ScheduledTask);
        assert_eq!(
            updater.scope,
            StartupScope::User,
            "it runs when Ana signs in"
        );
        assert!(!updater.enabled && !updater.can_change);
        assert_eq!(items[1].scope, StartupScope::System, "anyone's sign-in");
        assert!(items[1].enabled);
        let failing = FakeRunner::default();
        assert!(super::items(&failing, "schtasks.exe", "ana", &|_| None).is_empty());
    }

    #[test]
    fn tags_are_matched_whole() {
        assert_eq!(
            element("<EnabledX>1</EnabledX><Enabled>2</Enabled>", "Enabled").as_deref(),
            Some("2")
        );
        assert_eq!(block("<LogonTrigger />", "LogonTrigger"), Some(""));
        assert_eq!(block("<LogonTrigger id=\"x\" />", "LogonTrigger"), Some(""));
        assert_eq!(block("<Other/>", "LogonTrigger"), None);
    }
}
