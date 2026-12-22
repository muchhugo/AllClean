//! The system tools the uninstaller asks (codesign, pkgutil, launchctl, osascript), behind a
//! trait so tests can stand in for them.

use std::process::{Command, Stdio};

/// What a finished command printed, and whether it succeeded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Output {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

pub(crate) trait CommandRunner: Sync {
    /// Runs `program` with `args`, never through a shell. `None` when it could not start.
    fn run(&self, program: &str, args: &[&str]) -> Option<Output>;
}

/// Runs the real programs.
pub(crate) struct SystemRunner;

impl CommandRunner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Option<Output> {
        let out = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        Some(Output {
            success: out.status.success(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }
}

pub(crate) const CODESIGN: &str = "/usr/bin/codesign";
pub(crate) const PKGUTIL: &str = "/usr/sbin/pkgutil";
pub(crate) const LAUNCHCTL: &str = "/bin/launchctl";
pub(crate) const OSASCRIPT: &str = "/usr/bin/osascript";

/// The team that signs the app at `app`, from `codesign -dv`. `None` for an unsigned app,
/// one signed without a team (Apple's own, ad hoc) or when codesign can't read it.
pub(crate) fn team_id(runner: &dyn CommandRunner, app: &str) -> Option<String> {
    let out = runner.run(CODESIGN, &["-dv", "--verbose=2", app])?;
    // codesign writes what it displays to stderr.
    parse_team_id(&out.stderr).or_else(|| parse_team_id(&out.stdout))
}

pub(crate) fn parse_team_id(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("TeamIdentifier="))
        .map(str::trim)
        .filter(|id| is_team_id(id))
        .map(str::to_owned)
}

/// Apple's team ids are ten capital letters and digits, like `UBF8T346G9`.
pub(crate) fn is_team_id(text: &str) -> bool {
    text.len() == 10
        && text
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// The installer receipts on the Mac, from `pkgutil --pkgs`. Empty when it can't be read.
pub(crate) fn package_ids(runner: &dyn CommandRunner) -> Vec<String> {
    runner
        .run(PKGUTIL, &["--pkgs"])
        .filter(|out| out.success)
        .map(|out| {
            out.stdout
                .lines()
                .map(str::trim)
                .filter(|id| is_package_id(id))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// A package id goes into a command, so it may only hold the characters ids are made of.
pub(crate) fn is_package_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with(['.', '-'])
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[cfg(test)]
pub(crate) mod fake {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::{CommandRunner, Output};

    /// Answers from a table, by the program and its arguments joined with spaces, and
    /// remembers every call. Anything not in the table fails.
    #[derive(Default)]
    pub(crate) struct FakeRunner {
        pub answers: HashMap<String, Output>,
        pub calls: Mutex<Vec<Vec<String>>>,
    }

    impl FakeRunner {
        pub fn answer(mut self, command: &str, stdout: &str, stderr: &str, success: bool) -> Self {
            self.answers.insert(
                command.to_string(),
                Output {
                    success,
                    stdout: stdout.into(),
                    stderr: stderr.into(),
                },
            );
            self
        }

        pub fn calls(&self) -> Vec<Vec<String>> {
            self.calls.lock().unwrap().clone()
        }

        /// The calls to `program`, each as its arguments.
        pub fn calls_to(&self, program: &str) -> Vec<Vec<String>> {
            self.calls()
                .into_iter()
                .filter(|call| call[0] == program)
                .map(|call| call[1..].to_vec())
                .collect()
        }
    }

    impl CommandRunner for FakeRunner {
        fn run(&self, program: &str, args: &[&str]) -> Option<Output> {
            let mut call = vec![program.to_string()];
            call.extend(args.iter().map(|a| a.to_string()));
            let key = call.join(" ");
            self.calls.lock().unwrap().push(call);
            Some(self.answers.get(&key).cloned().unwrap_or(Output {
                success: false,
                stdout: String::new(),
                stderr: "not in the table".into(),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn team_ids_are_read_from_codesign() {
        let text = "Executable=/Applications/Word.app/Contents/MacOS/Word\nAuthority=Apple Root CA\nTeamIdentifier=UBF8T346G9\n";
        assert_eq!(parse_team_id(text).as_deref(), Some("UBF8T346G9"));
        assert_eq!(parse_team_id("TeamIdentifier=not set\n"), None);
        assert_eq!(parse_team_id("TeamIdentifier=../etc\n"), None);
        assert_eq!(parse_team_id(""), None);
    }

    #[test]
    fn package_ids_keep_only_plain_ids() {
        let runner = fake::FakeRunner::default().answer(
            "/usr/sbin/pkgutil --pkgs",
            "com.acme.app.pkg\ncom.apple.pkg.Core\nbad id; rm\n-x\n",
            "",
            true,
        );
        assert_eq!(
            package_ids(&runner),
            vec!["com.acme.app.pkg", "com.apple.pkg.Core"]
        );
    }
}
