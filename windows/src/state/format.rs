//! Sizes, speeds, durations and dates in the active language.

use super::i18n::Lang;

fn decimal(value: f64, digits: usize, lang: Lang) -> String {
    let text = format!("{value:.digits$}");
    if lang == Lang::Id { text.replace('.', ",") } else { text }
}

/// Uses 1024 steps with the unit names Windows Explorer shows.
pub fn bytes(value: u64, lang: Lang) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = value as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    // 1023.96 KB would print as "1024.0 KB".
    if unit > 0 && unit < UNITS.len() - 1 && size >= 1023.95 {
        size = 1.0;
        unit += 1;
    }
    let digits = if unit == 0 { 0 } else { 1 };
    format!("{} {}", decimal(size, digits, lang), UNITS[unit])
}

pub fn speed(per_second: u64, lang: Lang) -> String {
    format!("{}/{}", bytes(per_second, lang), if lang == Lang::Id { "dtk" } else { "s" })
}

pub fn percent(fraction: f32, lang: Lang) -> String {
    // Never round up to 100 while data is still missing.
    let value = (f64::from(fraction.clamp(0.0, 1.0)) * 1000.0).floor() / 10.0;
    let digits = usize::from(value.fract() != 0.0);
    format!("{}%", decimal(value, digits, lang))
}

pub fn duration(seconds: u64, lang: Lang) -> String {
    let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if h > 0 {
        lang.tf("time_hours_minutes", &[&h.to_string(), &m.to_string()])
    } else if m > 0 && s > 0 {
        lang.tf("time_minutes_seconds", &[&m.to_string(), &s.to_string()])
    } else if m > 0 {
        lang.tf("time_minutes", &[&m.to_string()])
    } else {
        lang.tf("time_seconds", &[&s.to_string()])
    }
}

/// Civil date and time parts in local time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

pub fn date_time(local: Option<Local>, lang: Lang) -> String {
    let Some(Local { year, month, day, hour, minute }) = local else {
        return lang.t("state_not_measured").to_string();
    };
    match lang {
        Lang::En => format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}"),
        Lang::Id => format!("{day:02}/{month:02}/{year} {hour:02}.{minute:02}"),
    }
}

pub fn clock(local: Option<Local>, lang: Lang) -> String {
    let Some(Local { hour, minute, .. }) = local else {
        return lang.t("state_not_measured").to_string();
    };
    let separator = if lang == Lang::Id { '.' } else { ':' };
    format!("{hour:02}{separator}{minute:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_follow_the_language() {
        assert_eq!(bytes(0, Lang::En), "0 B");
        assert_eq!(bytes(1536, Lang::En), "1.5 KB");
        assert_eq!(bytes(1536, Lang::Id), "1,5 KB");
        assert_eq!(bytes(1024 * 1024 - 1, Lang::En), "1.0 MB");
        assert_eq!(speed(1536, Lang::Id), "1,5 KB/dtk");
    }

    #[test]
    fn percent_never_claims_completion_early() {
        assert_eq!(percent(0.9999, Lang::En), "99.9%");
        assert_eq!(percent(1.0, Lang::En), "100%");
        assert_eq!(percent(0.125, Lang::Id), "12,5%");
    }

    #[test]
    fn cooldowns_are_readable() {
        assert_eq!(duration(42, Lang::En), "42 s");
        assert_eq!(duration(60, Lang::En), "1 min");
        assert_eq!(duration(95, Lang::Id), "1 mnt 35 dtk");
        assert_eq!(duration(3_720, Lang::En), "1 h 2 min");
    }

    #[test]
    fn dates_follow_the_language() {
        let local = Some(Local { year: 2026, month: 12, day: 5, hour: 9, minute: 7 });
        assert_eq!(date_time(local, Lang::En), "2026-12-05 09:07");
        assert_eq!(date_time(local, Lang::Id), "05/12/2026 09.07");
        assert_eq!(clock(local, Lang::Id), "09.07");
        assert_eq!(date_time(None, Lang::En), "Not available");
    }
}
