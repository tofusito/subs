//! Reglas puras: calendario de cobros y reparto de importes. Todo en céntimos enteros.
use chrono::{Datelike, Months, NaiveDate};

/// Un cobro puede adelantarse o retrasarse estos días y seguir siendo el previsto.
/// El hueco mínimo entre dos cobros es de 28 días, así que nunca hay dos candidatos.
pub const WINDOW_DAYS: i64 = 10;

/// Cobros previstos entre `from` y `to`, ambos incluidos. Parte siempre del día original,
/// de modo que un cobro del 31 vuelve al 31 después de febrero.
pub fn occurrences(anchor: NaiveDate, every: u32, ended: Option<NaiveDate>, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let last = ended.map_or(to, |e| e.min(to));
    let months = (from.year() - anchor.year()) * 12 + from.month() as i32 - anchor.month() as i32;
    let start = (months / every as i32 - 1).max(0) as u32;
    (start..)
        .map_while(|k| anchor.checked_add_months(Months::new(k * every)))
        .skip_while(|d| *d < from)
        .take_while(|d| *d <= last)
        .collect()
}

pub fn near(a: NaiveDate, b: NaiveDate) -> bool {
    (a - b).num_days().abs() <= WINDOW_DAYS
}

fn div_round(n: i64, d: i64) -> i64 {
    (2 * n + d).div_euclid(2 * d)
}

pub fn share(cents: i64, bp: i64) -> i64 {
    div_round(cents * bp, 10_000)
}
pub fn per_year(cents: i64, every: u32) -> i64 {
    div_round(cents * 12, every as i64)
}
pub fn per_month(cents: i64, every: u32) -> i64 {
    div_round(cents, every as i64)
}

/// Minúsculas y solo letras o números, para comparar conceptos bancarios.
pub fn normalize(s: &str) -> String {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    #[test]
    fn day_31_is_clamped_and_recovers() {
        assert_eq!(
            occurrences(d("2026-12-31"), 1, None, d("2027-01-01"), d("2027-04-30")),
            [d("2027-01-31"), d("2027-02-28"), d("2027-03-31"), d("2027-04-30")]
        );
    }
    #[test]
    fn yearly_from_leap_day() {
        assert_eq!(occurrences(d("2024-02-29"), 12, None, d("2027-01-01"), d("2028-12-31")), [d("2027-02-28"), d("2028-02-29")]);
    }
    #[test]
    fn never_before_first_nor_after_end() {
        assert_eq!(occurrences(d("2026-03-05"), 6, Some(d("2027-03-04")), d("2026-01-01"), d("2030-01-01")), [d("2026-03-05"), d("2026-09-05")]);
        assert!(occurrences(d("2026-03-05"), 1, None, d("2025-01-01"), d("2025-12-31")).is_empty());
    }
    #[test]
    fn prorating_rounds_half_up() {
        assert_eq!(per_month(7199, 12), 600);
        assert_eq!(per_year(2394, 6), 4788);
        assert_eq!(per_year(1000, 5), 2400);
        assert_eq!(share(2001, 5000), 1001);
    }
}
