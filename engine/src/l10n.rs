use serde::{Deserialize, Serialize};

/// The two languages the app speaks for now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Pt,
    #[default]
    En,
}

impl Lang {
    pub fn tr<'a>(self, pt: &'a str, en: &'a str) -> &'a str {
        match self {
            Lang::Pt => pt,
            Lang::En => en,
        }
    }

    /// Picks Portuguese for any "pt" language tag, English otherwise.
    pub fn from_tag(tag: &str) -> Lang {
        if tag.to_lowercase().starts_with("pt") {
            Lang::Pt
        } else {
            Lang::En
        }
    }

    /// "Unused for 3 months" style label.
    pub fn age(self, days: i64) -> String {
        if days >= 365 {
            let y = days / 365;
            return if y == 1 {
                self.tr("Sem uso há 1 ano", "Unused for 1 year").to_string()
            } else {
                match self {
                    Lang::Pt => format!("Sem uso há {y} anos"),
                    Lang::En => format!("Unused for {y} years"),
                }
            };
        }
        if days >= 60 {
            let m = days / 30;
            return match self {
                Lang::Pt => format!("Sem uso há {m} meses"),
                Lang::En => format!("Unused for {m} months"),
            };
        }
        match self {
            Lang::Pt => format!("Sem uso há {days} dias"),
            Lang::En => format!("Unused for {days} days"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages() {
        assert_eq!(Lang::Pt.age(400), "Sem uso há 1 ano");
        assert_eq!(Lang::En.age(800), "Unused for 2 years");
        assert_eq!(Lang::Pt.age(90), "Sem uso há 3 meses");
        assert_eq!(Lang::En.age(45), "Unused for 45 days");
        assert_eq!(Lang::from_tag("pt-BR"), Lang::Pt);
        assert_eq!(Lang::from_tag("en-US"), Lang::En);
    }
}
