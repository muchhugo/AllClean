use std::path::{Path, PathBuf};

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
        let rules = rules
            .iter()
            .filter(|r| !r.value.trim().is_empty())
            .filter_map(|r| match r.kind {
                RuleKind::Path => Some(Compiled::Path(fsutil::expand(&r.value, home))),
                RuleKind::Pattern => glob::Pattern::new(r.value.trim())
                    .ok()
                    .map(Compiled::Pattern),
            })
            .collect();
        Exclusions { rules }
    }

    /// True when the item is protected, lives inside something protected,
    /// or contains something protected.
    pub fn is_excluded(&self, path: &Path) -> bool {
        let name = fsutil::file_name(path);
        self.rules.iter().any(|rule| match rule {
            Compiled::Path(p) => path.starts_with(p) || p.starts_with(path),
            Compiled::Pattern(g) => g.matches(&name),
        })
    }

    /// True when the folder is protected or lives inside something protected.
    /// Used while walking project folders, where a root may contain a protected folder.
    pub fn is_inside_excluded(&self, path: &Path) -> bool {
        let name = fsutil::file_name(path);
        self.rules.iter().any(|rule| match rule {
            Compiled::Path(p) => path.starts_with(p),
            Compiled::Pattern(g) => g.matches(&name),
        })
    }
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
}
