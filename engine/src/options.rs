use std::path::{Path, PathBuf};

use glob::MatchOptions;
use unicode_normalization::UnicodeNormalization;

use crate::fsutil;
use crate::model::{Rule, RuleKind};

enum Compiled {
    Path(PathBuf),
    Pattern(glob::Pattern),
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
                RuleKind::Pattern => {
                    if let Ok(g) = glob::Pattern::new(&rule.value.trim().nfc().collect::<String>())
                    {
                        compiled.push(Compiled::Pattern(g));
                    }
                }
            }
        }
        Exclusions { rules: compiled }
    }

    /// True when the item is protected, lives inside something protected,
    /// or contains something protected.
    pub fn is_excluded(&self, path: &Path) -> bool {
        let folded = fold(path);
        let name = fsutil::file_name(path).nfc().collect::<String>();
        self.rules.iter().any(|rule| match rule {
            Compiled::Path(p) => folded.starts_with(p) || p.starts_with(&folded),
            Compiled::Pattern(g) => g.matches_with(&name, IGNORE_CASE),
        })
    }

    /// True when the folder is protected or lives inside something protected.
    /// Used while walking project folders, where a root may contain a protected folder.
    pub fn is_inside_excluded(&self, path: &Path) -> bool {
        let folded = fold(path);
        let name = fsutil::file_name(path).nfc().collect::<String>();
        self.rules.iter().any(|rule| match rule {
            Compiled::Path(p) => folded.starts_with(p),
            Compiled::Pattern(g) => g.matches_with(&name, IGNORE_CASE),
        })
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
