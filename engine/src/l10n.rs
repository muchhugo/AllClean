use serde::{Deserialize, Serialize};

/// The languages the app speaks: Portuguese, English and Spanish.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Pt,
    #[default]
    En,
    Es,
}

impl Lang {
    /// Picks the text for this language. Always pass all three, so nothing falls back silently.
    pub fn tr<'a>(self, pt: &'a str, en: &'a str, es: &'a str) -> &'a str {
        match self {
            Lang::Pt => pt,
            Lang::En => en,
            Lang::Es => es,
        }
    }

    /// Portuguese for any "pt" language tag, Spanish for any "es" tag, English otherwise.
    pub fn from_tag(tag: &str) -> Lang {
        let tag = tag.to_lowercase();
        if tag.starts_with("pt") {
            Lang::Pt
        } else if tag.starts_with("es") {
            Lang::Es
        } else {
            Lang::En
        }
    }

    /// "Unused for 3 months" style label.
    pub fn age(self, days: i64) -> String {
        if days >= 365 {
            let y = days / 365;
            return if y == 1 {
                self.tr(
                    "Sem uso há 1 ano",
                    "Unused for 1 year",
                    "Sin usar desde hace 1 año",
                )
                .to_string()
            } else {
                match self {
                    Lang::Pt => format!("Sem uso há {y} anos"),
                    Lang::En => format!("Unused for {y} years"),
                    Lang::Es => format!("Sin usar desde hace {y} años"),
                }
            };
        }
        if days >= 60 {
            let m = days / 30;
            return match self {
                Lang::Pt => format!("Sem uso há {m} meses"),
                Lang::En => format!("Unused for {m} months"),
                Lang::Es => format!("Sin usar desde hace {m} meses"),
            };
        }
        match self {
            Lang::Pt => format!("Sem uso há {days} dias"),
            Lang::En => format!("Unused for {days} days"),
            Lang::Es => format!("Sin usar desde hace {days} días"),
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
        assert_eq!(Lang::Es.age(90), "Sin usar desde hace 3 meses");
        assert_eq!(Lang::Es.age(400), "Sin usar desde hace 1 año");
    }

    #[test]
    fn tags() {
        assert_eq!(Lang::from_tag("pt-BR"), Lang::Pt);
        assert_eq!(Lang::from_tag("en-US"), Lang::En);
        assert_eq!(Lang::from_tag("es-MX"), Lang::Es);
        assert_eq!(Lang::from_tag("ES_es"), Lang::Es);
        assert_eq!(Lang::from_tag("fr-FR"), Lang::En);
    }

    #[test]
    fn spanish_round_trips_as_es() {
        assert_eq!(serde_json::to_string(&Lang::Es).unwrap(), "\"es\"");
        assert_eq!(serde_json::from_str::<Lang>("\"es\"").unwrap(), Lang::Es);
    }
}
