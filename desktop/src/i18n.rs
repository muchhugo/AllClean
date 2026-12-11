//! Portuguese when the system is set to Portuguese, English otherwise. Same rule as the Mac app.

use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use allclean_engine::Lang;

static LANG: OnceLock<Lang> = OnceLock::new();

pub fn lang() -> Lang {
    *LANG.get_or_init(|| {
        let tag = sys_locale::get_locale().unwrap_or_default();
        if tag.to_lowercase().starts_with("pt") {
            Lang::Pt
        } else {
            Lang::En
        }
    })
}

pub fn is_pt() -> bool {
    lang() == Lang::Pt
}

/// Picks the text for the current language.
pub fn tr(pt: &str, en: &str) -> String {
    if is_pt() {
        pt.to_string()
    } else {
        en.to_string()
    }
}

/// Like the Mac's ByteCountFormatter: "1,25" and "100", never "100,0".
fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if is_pt() {
        text.replace('.', ",")
    } else {
        text.to_string()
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
pub fn count(n: usize, pt: (&str, &str), en: (&str, &str)) -> String {
    let (one, many) = if is_pt() { pt } else { en };
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "1 selecionado" / "3 selecionados", "3 selected".
pub fn selected(count: usize) -> String {
    match (is_pt(), count) {
        (true, 1) => "1 selecionado".into(),
        (true, n) => format!("{n} selecionados"),
        (false, n) => format!("{n} selected"),
    }
}

pub fn age(days: i64) -> String {
    lang().age(days)
}

/// "5 minutes ago", "há 5 minutos".
pub fn relative(when: SystemTime) -> String {
    let secs = SystemTime::now()
        .duration_since(when)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    let (n, pt_one, pt_many, en_one, en_many) = match secs {
        0..60 => return tr("agora mesmo", "just now"),
        60..3_600 => (secs / 60, "minuto", "minutos", "minute", "minutes"),
        3_600..86_400 => (secs / 3_600, "hora", "horas", "hour", "hours"),
        _ => (secs / 86_400, "dia", "dias", "day", "days"),
    };
    let one = n == 1;
    tr(
        &format!("há {n} {}", if one { pt_one } else { pt_many }),
        &format!("{n} {} ago", if one { en_one } else { en_many }),
    )
}

/// "Jan 5, 2027" style date for notes on rules.
pub fn today() -> String {
    let days = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
        / 86_400;
    let (y, m, d) = civil(days);
    const PT: [&str; 12] = [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ];
    const EN: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let i = (m - 1) as usize;
    tr(
        &format!("{d} de {} de {y}", PT[i]),
        &format!("{} {d}, {y}", EN[i]),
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
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(19_723), (2024, 1, 1));
        assert_eq!(civil(20_513), (2026, 3, 1));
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
