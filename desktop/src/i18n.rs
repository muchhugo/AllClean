//! Portuguese when the system is set to Portuguese, Spanish when it is set to Spanish,
//! English otherwise. Same rule as the Mac app. A language picked in Settings wins over
//! the system one.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, SystemTime};

use allclean_engine::Lang;

static SYSTEM: OnceLock<Lang> = OnceLock::new();
/// The language picked in Settings: 0 follows the system.
static CHOSEN: AtomicU8 = AtomicU8::new(0);

fn system() -> Lang {
    *SYSTEM.get_or_init(|| Lang::from_tag(&sys_locale::get_locale().unwrap_or_default()))
}

pub fn lang() -> Lang {
    match CHOSEN.load(Ordering::Relaxed) {
        1 => Lang::Pt,
        2 => Lang::En,
        3 => Lang::Es,
        _ => system(),
    }
}

/// Uses this language from now on; `None` goes back to the system one.
pub fn set_lang(lang: Option<Lang>) {
    let code = match lang {
        None => 0,
        Some(Lang::Pt) => 1,
        Some(Lang::En) => 2,
        Some(Lang::Es) => 3,
    };
    CHOSEN.store(code, Ordering::Relaxed);
}

/// Picks the text for the current language.
pub fn tr(pt: &str, en: &str, es: &str) -> String {
    lang().tr(pt, en, es).to_string()
}

/// Like the Mac's ByteCountFormatter: "1,25" and "100", never "100,0".
fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    match lang() {
        // Most Spanish-speaking countries write "1,25" too.
        Lang::Pt | Lang::Es => text.replace('.', ","),
        Lang::En => text.to_string(),
    }
}

/// Sizes the way the Mac shows them: decimal units, like "1,25 GB".
pub fn bytes(b: u64) -> String {
    let b = b as f64;
    if b < 1_000.0 {
        return format!("{} bytes", b as u64);
    }
    if b < 1_000_000.0 {
        return format!("{} KB", (b / 1_000.0).round() as u64);
    }
    if b < 1_000_000_000.0 {
        return format!("{} MB", decimal(b / 1_000_000.0, 1));
    }
    if b < 1_000_000_000_000.0 {
        return format!("{} GB", decimal(b / 1_000_000_000.0, 2));
    }
    format!("{} TB", decimal(b / 1_000_000_000_000.0, 2))
}

/// "1 item" / "3 itens": a count with its noun in singular or plural.
pub fn count(n: usize, pt: (&str, &str), en: (&str, &str), es: (&str, &str)) -> String {
    let (one, many) = match lang() {
        Lang::Pt => pt,
        Lang::En => en,
        Lang::Es => es,
    };
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "1 selecionado" / "3 selecionados", "3 selected", "3 seleccionados".
pub fn selected(count: usize) -> String {
    match (lang(), count) {
        (Lang::Pt, 1) => "1 selecionado".into(),
        (Lang::Pt, n) => format!("{n} selecionados"),
        (Lang::En, n) => format!("{n} selected"),
        (Lang::Es, 1) => "1 seleccionado".into(),
        (Lang::Es, n) => format!("{n} seleccionados"),
    }
}

/// "Sem uso há 3 meses", or plain words for today and one day, where counting reads oddly.
/// The action bar's line before anything is ticked: words, not "0 selected · 0 bytes".
pub fn nothing_selected() -> String {
    tr("Nada selecionado", "Nothing selected", "Nada seleccionado")
}

/// The action bar's line: "3 selecionados · 1,2 GB", or [`nothing_selected`].
pub fn selected_size(count: usize, size: u64) -> String {
    if count == 0 {
        nothing_selected()
    } else {
        format!("{} · {}", selected(count), bytes(size))
    }
}

pub fn age(days: i64) -> String {
    match days {
        ..=0 => tr("Usado hoje", "Used today", "Usado hoy"),
        1 => tr(
            "Sem uso há 1 dia",
            "Unused for 1 day",
            "Sin usar desde hace 1 día",
        ),
        _ => lang().age(days),
    }
}

/// "5 minutes ago", "há 5 minutos", "hace 5 minutos".
pub fn relative(when: SystemTime) -> String {
    let secs = SystemTime::now()
        .duration_since(when)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    // Singular and plural of the unit in Portuguese, English and Spanish.
    let (n, pt, en, es) = match secs {
        0..60 => return tr("agora mesmo", "just now", "justo ahora"),
        60..3_600 => (
            secs / 60,
            ("minuto", "minutos"),
            ("minute", "minutes"),
            ("minuto", "minutos"),
        ),
        3_600..86_400 => (
            secs / 3_600,
            ("hora", "horas"),
            ("hour", "hours"),
            ("hora", "horas"),
        ),
        _ => (
            secs / 86_400,
            ("dia", "dias"),
            ("day", "days"),
            ("día", "días"),
        ),
    };
    let pick = |(one, many): (&'static str, &'static str)| if n == 1 { one } else { many };
    tr(
        &format!("há {n} {}", pick(pt)),
        &format!("{n} {} ago", pick(en)),
        &format!("hace {n} {}", pick(es)),
    )
}

/// "Jan 5, 2027" style date for notes on rules.
pub fn today() -> String {
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    date(secs)
}

/// The day of a moment given in seconds since 1970, like "5 de jan de 2027" or "Jan 5, 2027".
pub fn date(secs: f64) -> String {
    let (y, m, d) = civil((secs / 86_400.0).floor() as i64);
    const PT: [&str; 12] = [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ];
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const ES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
    ];
    let i = (m - 1) as usize;
    tr(
        &format!("{d} de {} de {y}", PT[i]),
        &format!("{} {d}, {y}", EN[i]),
        &format!("{d} de {} de {y}", ES[i]),
    )
}

/// Days since 1970 to a calendar date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_name_the_day_month_and_year() {
        // 2024-01-01 at noon.
        let text = date(19_723.0 * 86_400.0 + 43_200.0);
        assert!(text.contains("2024") && text.contains('1'), "{text}");
    }

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
        assert_eq!(civil(20_513), (2026, 3, 1));
    }

    #[test]
    fn a_picked_language_wins_over_the_system() {
        // Other tests read the language too, so they only check what every language shares.
        set_lang(Some(Lang::Es));
        assert_eq!(lang(), Lang::Es);
        assert_eq!(tr("Sair", "Quit", "Salir"), "Salir");
        assert_eq!(selected(3), "3 seleccionados");
        assert_eq!(
            count(
                1,
                ("item", "itens"),
                ("item", "items"),
                ("elemento", "elementos")
            ),
            "1 elemento"
        );
        set_lang(Some(Lang::Pt));
        assert_eq!(selected(1), "1 selecionado");
        set_lang(None);
        assert_eq!(lang(), system());
    }

    #[test]
    fn recent_ages_never_count_zero_or_one_in_plural() {
        for days in [0, 1] {
            let text = age(days);
            assert!(!text.contains(" 0 ") && !text.contains("1 dias"), "{text}");
            assert!(
                !text.contains("1 days") && !text.contains("1 días"),
                "{text}"
            );
        }
    }

    #[test]
    fn sizes_use_decimal_units() {
        assert_eq!(bytes(999), "999 bytes");
        assert!(bytes(1_500_000).ends_with(" MB"));
        assert!(bytes(2_340_000_000).starts_with("2"));
        assert_eq!(bytes(100_000_000).replace(',', "."), "100 MB");
        assert_eq!(bytes(1_000_000_000).replace(',', "."), "1 GB");
        assert_eq!(bytes(1_250_000_000).replace(',', "."), "1.25 GB");
    }
}
