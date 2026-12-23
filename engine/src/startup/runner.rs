//! Running the system's own tools (launchctl, systemctl, schtasks), behind a seam so tests
//! can stand in for them.

use std::process::{Command, Stdio};

/// Runs a program and gives back what it printed, or its error text.
pub trait Runner {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String>;
}

/// Runs the real program: no input, no shell, and no window on Windows.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let out = command.output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(decode(&out.stdout))
        } else {
            let said = decode(&out.stderr).trim().to_string();
            Err(if said.is_empty() {
                format!("{program} failed ({})", out.status)
            } else {
                said
            })
        }
    }
}

/// Text a tool printed: UTF-16 when it starts with that byte order mark (as some Windows
/// tools write to a pipe), UTF-8 otherwise.
pub fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;

    use super::Runner;

    /// Answers each command from a list of (start of the command line, answer) pairs and
    /// keeps every command line it was given.
    #[derive(Default)]
    pub struct FakeRunner {
        pub answers: Vec<(String, Result<String, String>)>,
        pub calls: RefCell<Vec<String>>,
    }

    impl FakeRunner {
        pub fn answer(mut self, starts_with: &str, answer: Result<&str, &str>) -> FakeRunner {
            let answer = answer.map(str::to_string).map_err(str::to_string);
            self.answers.push((starts_with.to_string(), answer));
            self
        }
    }

    impl Runner for FakeRunner {
        fn run(&self, program: &str, args: &[&str]) -> Result<String, String> {
            let line = std::iter::once(program)
                .chain(args.iter().copied())
                .collect::<Vec<_>>()
                .join(" ");
            self.calls.borrow_mut().push(line.clone());
            self.answers
                .iter()
                .find(|(start, _)| line.starts_with(start.as_str()))
                .map(|(_, answer)| answer.clone())
                .unwrap_or_else(|| Err(format!("no answer for {line}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_output_is_read() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "Tarefa é".encode_utf16() {
            bytes.extend(unit.to_le_bytes());
        }
        assert_eq!(decode(&bytes), "Tarefa é");
        assert_eq!(decode("plain".as_bytes()), "plain");
    }
}
