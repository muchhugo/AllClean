//! Reads the command a Windows program registers to remove itself (`UninstallString`), so
//! it can be started without a shell.
//!
//! The text comes from the registry, where any installer, or anything with the person's
//! rights, can write it. It is never handed to `cmd.exe`: only one `.exe` at an absolute
//! path is ever started, with the rest of the line as its own arguments, so `&`, `|` or `>`
//! mean nothing. Shells and script hosts are refused, and so is anything else this reader
//! can't take apart for sure. A refused program can still be removed through Windows'
//! own Settings page.

use crate::startup::windows::expand;

/// What to start to remove a program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Launch {
    /// An `.exe` at an absolute path, and the arguments it is given, as written.
    Program { path: String, args: String },
    /// A Windows Installer product, removed with `msiexec /x {product}`.
    Msi { product: String },
}

/// Why a command line was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    Empty,
    /// A line break, a NUL or another control character.
    ControlCharacter,
    /// No `.exe` could be told apart, or a quote is never closed.
    NoProgram,
    /// Not a full path on a drive (`C:\...`): relative, a network share, or with `..`.
    NotAbsolute,
    /// A shell, a script host or another program that runs what it is told.
    Interpreter,
    /// `msiexec` without a product to remove.
    UnknownMsiForm,
}

/// Programs that run commands or scripts given to them. An uninstall line that starts one
/// of these could do anything, so it is never started from here.
const INTERPRETERS: &[&str] = &[
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "powershell_ise.exe",
    "wscript.exe",
    "cscript.exe",
    "mshta.exe",
    "rundll32.exe",
    "regsvr32.exe",
    "conhost.exe",
    "explorer.exe",
    "bash.exe",
    "wsl.exe",
    "wslhost.exe",
    "sh.exe",
    "schtasks.exe",
    "reg.exe",
    "regedit.exe",
    "certutil.exe",
    "bitsadmin.exe",
    "msbuild.exe",
    "installutil.exe",
    "wmic.exe",
    "forfiles.exe",
    "pcalua.exe",
    "msdt.exe",
    "hh.exe",
    "python.exe",
    "pythonw.exe",
    "node.exe",
    "java.exe",
    "javaw.exe",
];

/// Reads an uninstall command line. `env` gives environment variables, for `%NAME%`.
pub(crate) fn parse(raw: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<Launch, Refused> {
    if raw.chars().any(char::is_control) {
        return Err(Refused::ControlCharacter);
    }
    let line = expand(raw.trim(), env);
    let line = line.trim();
    if line.is_empty() {
        return Err(Refused::Empty);
    }
    if line.chars().any(char::is_control) {
        return Err(Refused::ControlCharacter);
    }
    // "MsiExec.exe /X{...}" is often written without a path, and sometimes without ".exe".
    let first_word = line.split_whitespace().next().unwrap_or_default();
    if first_word.eq_ignore_ascii_case("msiexec") {
        return msi(&line[first_word.len()..]);
    }
    let (program, args) = split_program(line).ok_or(Refused::NoProgram)?;
    if base_name(program).eq_ignore_ascii_case("msiexec.exe") {
        return msi(args);
    }
    check_program(program)?;
    Ok(Launch::Program {
        path: program.to_string(),
        args: args.to_string(),
    })
}

/// The program and the rest of the line: the quoted part, or up to the first `.exe` that
/// ends a word, so an unquoted path with spaces keeps them.
fn split_program(line: &str) -> Option<(&str, &str)> {
    if let Some(rest) = line.strip_prefix('"') {
        let end = rest.find('"')?;
        let (program, after) = (&rest[..end], &rest[end + 1..]);
        // `"a.exe"x` is not one program and its arguments.
        if !after.is_empty() && !after.starts_with(char::is_whitespace) {
            return None;
        }
        return Some((program, after.trim()));
    }
    // ASCII lowercase keeps every byte where it was, so its positions fit `line`.
    let lower = line.to_ascii_lowercase();
    let mut from = 0;
    while let Some(found) = lower[from..].find(".exe") {
        let end = from + found + ".exe".len();
        let after = &line[end..];
        if after.is_empty() || after.starts_with(char::is_whitespace) {
            return Some((&line[..end], after.trim()));
        }
        from = end;
    }
    None
}

/// An `.exe` at a full path on a drive, with no step up, no stream and no wildcard, that is
/// not a shell or script host.
fn check_program(path: &str) -> Result<(), Refused> {
    let name = base_name(path).to_ascii_lowercase();
    if INTERPRETERS.contains(&name.as_str()) {
        return Err(Refused::Interpreter);
    }
    let bytes = path.as_bytes();
    let on_drive =
        bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    if !on_drive {
        return Err(Refused::NotAbsolute);
    }
    let rest = &path[3..];
    if rest.contains(['"', '<', '>', '|', '*', '?', '%', '/', ':']) {
        return Err(Refused::NotAbsolute);
    }
    if rest
        .split('\\')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(Refused::NotAbsolute);
    }
    if !name.ends_with(".exe")
        || name
            .trim_end_matches(".exe")
            .trim_end_matches('.')
            .is_empty()
    {
        return Err(Refused::NoProgram);
    }
    Ok(())
}

fn base_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// The product an `msiexec` line removes: `/X{GUID}` or `/I{GUID}` (the second opens the
/// product's own page, where removing is one choice; removing is asked for directly).
fn msi(args: &str) -> Result<Launch, Refused> {
    let args = args.trim_start();
    let switch = args.get(..2).unwrap_or_default().to_ascii_lowercase();
    if !["/x", "/i", "-x", "-i"].contains(&switch.as_str()) {
        return Err(Refused::UnknownMsiForm);
    }
    let rest = args[2..].trim_start();
    let product = rest.get(..GUID_LEN).ok_or(Refused::UnknownMsiForm)?;
    if !is_guid(product) {
        return Err(Refused::UnknownMsiForm);
    }
    Ok(Launch::Msi {
        product: product.to_ascii_uppercase(),
    })
}

const GUID_LEN: usize = 38;

/// `{12345678-ABCD-1234-ABCD-1234567890AB}`.
pub(crate) fn is_guid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == GUID_LEN
        && bytes[0] == b'{'
        && bytes[GUID_LEN - 1] == b'}'
        && bytes[1..GUID_LEN - 1]
            .iter()
            .enumerate()
            .all(|(i, b)| match i {
                8 | 13 | 18 | 23 => *b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "{23170F69-40C1-2702-2301-000001000000}";

    fn env(name: &str) -> Option<String> {
        match name.to_ascii_lowercase().as_str() {
            "programfiles" => Some(r"C:\Program Files".into()),
            "comspec" => Some(r"C:\Windows\system32\cmd.exe".into()),
            _ => None,
        }
    }

    fn read(raw: &str) -> Result<Launch, Refused> {
        parse(raw, &env)
    }

    fn program(path: &str, args: &str) -> Result<Launch, Refused> {
        Ok(Launch::Program {
            path: path.into(),
            args: args.into(),
        })
    }

    #[test]
    fn quoted_and_unquoted_programs_keep_their_spaces() {
        assert_eq!(
            read(r#""C:\Program Files\Foo\unins000.exe" /SILENT"#),
            program(r"C:\Program Files\Foo\unins000.exe", "/SILENT")
        );
        assert_eq!(
            read(r"C:\Program Files\Foo Bar\uninstall.exe /S"),
            program(r"C:\Program Files\Foo Bar\uninstall.exe", "/S")
        );
        // ".exe" inside a folder name does not end the program.
        assert_eq!(
            read(r"C:\Tools\my.exes\un.exe --remove"),
            program(r"C:\Tools\my.exes\un.exe", "--remove")
        );
        assert_eq!(
            read(r"%ProgramFiles%\Foo\uninst.exe"),
            program(r"C:\Program Files\Foo\uninst.exe", "")
        );
    }

    #[test]
    fn shell_operators_stay_arguments_of_the_program() {
        // Never run through cmd.exe: "& del" reaches a.exe as text and does nothing else.
        assert_eq!(
            read(r#""C:\Apps\a.exe" & del C:\Windows\x"#),
            program(r"C:\Apps\a.exe", r"& del C:\Windows\x")
        );
        assert_eq!(
            read(r#""C:\Apps\a.exe" | calc.exe > out"#),
            program(r"C:\Apps\a.exe", "| calc.exe > out")
        );
    }

    #[test]
    fn shells_scripts_and_odd_paths_are_refused() {
        for raw in [
            r"cmd.exe /c del C:\x",
            r"C:\Windows\System32\cmd.exe /c rd /s /q C:\",
            r#""C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe" -c rm"#,
            "%ComSpec% /c del x",
            r"C:\Windows\System32\rundll32.exe foo.dll,Uninstall",
            r#""C:\x\CMD.EXE""#,
        ] {
            assert_eq!(read(raw), Err(Refused::Interpreter), "{raw}");
        }
        for raw in [
            "uninstall.exe /S",
            r"\\server\share\uninstall.exe",
            r"C:\Apps\..\Windows\System32\evil.exe",
            r"C:\Apps\\double.exe",
            r"C:/Apps/a.exe",
            r"%UNKNOWN%\a.exe",
        ] {
            assert_eq!(read(raw), Err(Refused::NotAbsolute), "{raw}");
        }
        for raw in [
            r"C:\Apps\remove.bat",
            r"C:\Apps\remove.cmd /q",
            r"C:\Apps\a.exe.bat",
            r"C:\Apps\a.exe:stream",
            r#""C:\Apps\a.exe"#,
            r#""C:\Apps\a.exe"x"#,
            r"C:\Apps\.exe",
        ] {
            assert_eq!(read(raw), Err(Refused::NoProgram), "{raw}");
        }
        assert_eq!(read("  "), Err(Refused::Empty));
        assert_eq!(
            read("C:\\Apps\\a.exe\r\ncmd.exe"),
            Err(Refused::ControlCharacter)
        );
    }

    #[test]
    fn msiexec_lines_become_a_product_to_remove() {
        let msi = Ok(Launch::Msi {
            product: GUID.into(),
        });
        for raw in [
            format!("MsiExec.exe /X{GUID}"),
            format!("MsiExec.exe /I{GUID}"),
            format!("msiexec /x {}", GUID.to_lowercase()),
            format!(r#""C:\Windows\System32\msiexec.exe" /X{GUID} /qn"#),
            format!(r"C:\Windows\SysWOW64\MsiExec.exe -x{GUID}"),
        ] {
            assert_eq!(read(&raw), msi, "{raw}");
        }
        for raw in [
            "MsiExec.exe /X".to_string(),
            "MsiExec.exe /X{not-a-guid}".to_string(),
            format!("MsiExec.exe /p {GUID}"),
            format!("MsiExec.exe /X{GUID}\n&calc"),
        ] {
            assert!(read(&raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn guids_are_checked_strictly() {
        assert!(is_guid(GUID));
        assert!(!is_guid("{23170F69-40C1-2702-2301-00000100000}"));
        assert!(!is_guid("{23170F69-40C1-2702-2301-00000100000G}"));
        assert!(!is_guid("23170F69-40C1-2702-2301-000001000000"));
    }
}
