use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use glob::MatchOptions;
use unicode_normalization::UnicodeNormalization;

use crate::fsutil;
use crate::model::{Rule, RuleKind};

enum Compiled {
    Path(PathBuf),
    /// A pattern for the item's name, like `*.psd`.
    Pattern(glob::Pattern),
    /// A pattern with a folder in it, like `~/Projects/*/assets` or `art/*.psd`, for the
    /// item's whole path.
    PathPattern(glob::Pattern),
}

/// The "never delete" list, ready to check paths against.
pub struct Exclusions {
    rules: Vec<Compiled>,
}

impl Exclusions {
    pub fn new(rules: &[Rule], home: &Path) -> Exclusions {
        let mut compiled = Vec::new();
        for rule in rules.iter().filter(|r| !r.value.trim().is_empty()) {
            match rule.kind {
                RuleKind::Path => {
                    // Keep the rule as written and as it really is on disk, so a link,
                    // junction or short name in either the rule or the item can't miss it.
                    let written = fsutil::expand(rule.value.trim(), home);
                    let real = fold(&fsutil::real_path(&written));
                    let written = fold(&written);
                    if real != written {
                        compiled.push(Compiled::Path(real));
                    }
                    compiled.push(Compiled::Path(written));
                }
                RuleKind::Pattern => compiled.extend(compile_pattern(rule.value.trim(), home)),
            }
        }
        Exclusions { rules: compiled }
    }

    fn has_patterns(&self) -> bool {
        self.rules
            .iter()
            .any(|r| matches!(r, Compiled::Pattern(_) | Compiled::PathPattern(_)))
    }

    /// True when a pattern rule matches `path` itself: its name, or its whole path.
    fn pattern_matches(&self, path: &Path) -> bool {
        let name = fsutil::file_name(path).nfc().collect::<String>();
        let whole = slashed(&fold(path));
        self.rules.iter().any(|rule| match rule {
            Compiled::Pattern(g) => g.matches_with(&name, IGNORE_CASE),
            Compiled::PathPattern(g) => g.matches_with(&whole, IGNORE_CASE),
            Compiled::Path(_) => false,
        })
    }

    /// True when something inside the folder `dir` matches a pattern rule, so the folder
    /// can't go as a whole. Links are not followed. Something that can't be read counts as
    /// a match, since it can't be checked. A file or a link is not looked into.
    pub fn holds_pattern_match(&self, dir: &Path) -> bool {
        if !self.has_patterns() || !fsutil::is_real_dir(dir) {
            return false;
        }
        // Rules are written against the path as given and as it really is on disk.
        let real = fsutil::real_path(dir);
        for entry in walkdir::WalkDir::new(dir)
            .min_depth(1)
            .follow_links(false)
            .follow_root_links(false)
        {
            let entry = match entry {
                Ok(entry) => entry,
                // Gone since the listing: nothing there to protect.
                Err(err)
                    if err
                        .io_error()
                        .is_some_and(|e| e.kind() == ErrorKind::NotFound) =>
                {
                    continue;
                }
                Err(_) => return true,
            };
            let inside = entry.path().strip_prefix(dir).unwrap_or(entry.path());
            if self.pattern_matches(entry.path()) || self.pattern_matches(&real.join(inside)) {
                return true;
            }
        }
        false
    }

    /// True when the item is protected, lives inside something protected,
    /// or contains something protected.
    pub fn is_excluded(&self, path: &Path) -> bool {
        let folded = fold(path);
        self.pattern_matches(path)
            || self.rules.iter().any(|rule| match rule {
                Compiled::Path(p) => folded.starts_with(p) || p.starts_with(&folded),
                _ => false,
            })
    }

    /// True when the folder is protected or lives inside something protected.
    /// Used while walking project folders, where a root may contain a protected folder.
    pub fn is_inside_excluded(&self, path: &Path) -> bool {
        let folded = fold(path);
        self.pattern_matches(path)
            || self.rules.iter().any(|rule| match rule {
                Compiled::Path(p) => folded.starts_with(p),
                _ => false,
            })
    }
}

/// A pattern rule, ready to match. Without a folder in it, it is for names (`*.psd`).
/// With one, it is for whole paths: `~/` stands for the home folder (as written and as it
/// really is on disk), a full path matches from the top, and anything else matches at
/// any depth, so `art/*.psd` protects every `.psd` in any folder named `art`.
fn compile_pattern(raw: &str, home: &Path) -> Vec<Compiled> {
    let raw = raw.nfc().collect::<String>();
    if !raw.contains('/') && !(cfg!(windows) && raw.contains('\\')) {
        return glob::Pattern::new(&raw)
            .map(Compiled::Pattern)
            .into_iter()
            .collect();
    }
    let raw = slashed(&raw);
    let mut anchored: Vec<String> = Vec::new();
    if let Some(rest) = raw.strip_prefix("~/") {
        for base in [home.to_path_buf(), fsutil::real_path(home)] {
            let base = glob::Pattern::escape(&slashed(&fold(&base)));
            let full = format!("{}/{rest}", base.trim_end_matches('/'));
            if !anchored.contains(&full) {
                anchored.push(full);
            }
        }
    } else if Path::new(&raw).is_absolute() || raw.starts_with('/') {
        anchored.push(raw);
    } else {
        anchored.push(format!("**/{raw}"));
    }
    anchored
        .iter()
        .filter_map(|p| glob::Pattern::new(&p.to_lowercase()).ok())
        .map(Compiled::PathPattern)
        .collect()
}

/// The path as text with `/` between folders, the way path patterns are written.
fn slashed(path: &(impl AsRef<std::ffi::OsStr> + ?Sized)) -> String {
    let text = path.as_ref().to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

const IGNORE_CASE: MatchOptions = MatchOptions {
    case_sensitive: false,
    require_literal_separator: false,
    require_literal_leading_dot: false,
};

/// Mac and Windows disks ignore case, and a name typed by hand may use another Unicode form
/// than the one on disk. Rules and paths are compared in this one form so neither slips through.
/// On disks that do care about case this only protects more, never less.
fn fold(path: &Path) -> PathBuf {
    PathBuf::from(
        path.to_string_lossy()
            .nfc()
            .collect::<String>()
            .to_lowercase(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(kind: RuleKind, v: &str) -> Rule {
        Rule {
            kind,
            value: v.into(),
            note: String::new(),
        }
    }

    #[test]
    fn paths_and_patterns() {
        let home = PathBuf::from("/Users/a");
        let ex = Exclusions::new(
            &[
                rule(RuleKind::Path, "~/Documents"),
                rule(RuleKind::Pattern, "*.psd"),
            ],
            &home,
        );
        assert!(ex.is_excluded(Path::new("/Users/a/Documents")));
        assert!(ex.is_excluded(Path::new("/Users/a/Documents/x/y")));
        assert!(
            ex.is_excluded(Path::new("/Users/a")),
            "a folder that holds something protected"
        );
        assert!(!ex.is_excluded(Path::new("/Users/a/Doc")));
        assert!(!ex.is_excluded(Path::new("/Users/a/Documents2")));
        assert!(ex.is_excluded(Path::new("/Users/a/Downloads/art.psd")));
        assert!(!ex.is_inside_excluded(Path::new("/Users/a")));
        assert!(ex.is_inside_excluded(Path::new("/Users/a/Documents/code")));
    }

    #[test]
    fn patterns_with_a_folder_match_the_whole_path() {
        let home = PathBuf::from("/Users/a");
        let ex = Exclusions::new(
            &[
                rule(RuleKind::Pattern, "~/Projects/*/secret.txt"),
                rule(RuleKind::Pattern, "art/*.psd"),
                rule(RuleKind::Pattern, "/data/keep/*"),
            ],
            &home,
        );
        assert!(ex.is_excluded(Path::new("/Users/a/Projects/site/secret.txt")));
        assert!(ex.is_excluded(Path::new("/Users/a/projects/site/SECRET.txt")));
        assert!(!ex.is_excluded(Path::new("/Users/b/Projects/site/secret.txt")));
        assert!(ex.is_excluded(Path::new("/Users/a/Downloads/art/cover.psd")));
        assert!(ex.is_excluded(Path::new("/Volumes/x/art/old/cover.psd")));
        assert!(!ex.is_excluded(Path::new("/Users/a/Downloads/cover.psd")));
        assert!(ex.is_excluded(Path::new("/data/keep/a.bin")));
        assert!(!ex.is_excluded(Path::new("/other/data/keep/a.bin")));
        assert!(ex.is_inside_excluded(Path::new("/Users/a/Projects/site/secret.txt")));
    }

    fn sandbox(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("allclean-options-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_folder_holding_a_pattern_match_is_found() {
        let dir = sandbox("inside");
        let art = dir.join("art");
        std::fs::create_dir_all(art.join("deep")).unwrap();
        std::fs::write(art.join("deep/cover.PSD"), b"x").unwrap();
        std::fs::write(art.join("notes.txt"), b"x").unwrap();
        let home = dir.join("home");
        let psd = Exclusions::new(&[rule(RuleKind::Pattern, "*.psd")], &home);
        assert!(psd.holds_pattern_match(&art));
        assert!(
            !psd.holds_pattern_match(&art.join("notes.txt")),
            "not a folder"
        );
        let txt_in_art = Exclusions::new(&[rule(RuleKind::Pattern, "deep/*.psd")], &home);
        assert!(txt_in_art.holds_pattern_match(&art));
        let other = Exclusions::new(&[rule(RuleKind::Pattern, "*.kra")], &home);
        assert!(!other.holds_pattern_match(&art));
        let paths_only = Exclusions::new(&[rule(RuleKind::Path, "~/Documents")], &home);
        assert!(!paths_only.holds_pattern_match(&art));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A link inside the folder leaves with the folder, not what it points to.
    #[cfg(unix)]
    #[test]
    fn links_inside_a_folder_are_not_followed() {
        let dir = sandbox("links");
        std::fs::create_dir_all(dir.join("art")).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere")).unwrap();
        std::fs::write(dir.join("elsewhere/cover.psd"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.join("elsewhere"), dir.join("art/link")).unwrap();
        let ex = Exclusions::new(&[rule(RuleKind::Pattern, "*.psd")], &dir);
        assert!(!ex.holds_pattern_match(&dir.join("art")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignores_case_and_unicode_form() {
        let home = PathBuf::from("/Users/a");
        let ex = Exclusions::new(
            &[
                rule(RuleKind::Path, "~/projects/Café"),
                rule(RuleKind::Pattern, "*.psd"),
            ],
            &home,
        );
        // "Cafe\u{301}" is how the Mac disk writes "Café".
        assert!(ex.is_excluded(Path::new("/Users/a/Projects/Cafe\u{301}/node_modules")));
        assert!(ex.is_excluded(Path::new("/Users/a/Downloads/ART.PSD")));
        assert!(!ex.is_excluded(Path::new("/Users/a/Projects/Cafeteria")));
    }
}
