use chrono::NaiveDate;
use rust_decimal::Decimal;

/// Exact 107 column names of the official decisions template, in order.
pub fn decisions_columns() -> Vec<&'static str> {
    include_str!("../../schema/decisions_header.txt")
        .lines()
        .filter(|l| !l.is_empty())
        .collect()
}

/// Exact 56 column names of the facts CSV (methodical recommendations 8.1.8).
pub fn facts_columns() -> Vec<&'static str> {
    include_str!("../../schema/facts_header.txt")
        .lines()
        .filter(|l| !l.is_empty())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateFmt {
    Dmy,
    Iso,
}

impl DateFmt {
    pub fn from_setting(s: &str) -> Self {
        match s.trim() {
            "yyyy-MM-dd" | "iso" | "ISO" => DateFmt::Iso,
            _ => DateFmt::Dmy,
        }
    }
}

/// Business/CSV output options resolved from settings.
#[derive(Debug, Clone)]
pub struct CsvOptions {
    pub separator: u8,
    pub date_fmt: DateFmt,
}

impl Default for CsvOptions {
    fn default() -> Self {
        Self { separator: b',', date_fmt: DateFmt::Dmy }
    }
}

pub fn fmt_bool(b: bool) -> String {
    if b { "true".into() } else { "false".into() }
}

/// Canonical decimal text: no exponent, no trailing zeros, dot separator.
pub fn fmt_decimal(d: Decimal) -> String {
    let n = d.normalize();
    let s = n.to_string();
    if s == "-0" { "0".into() } else { s }
}

/// Normalize an arbitrary decimal string (may use comma) to canonical form.
pub fn normalize_decimal(raw: &str) -> Option<String> {
    let t = raw.trim().replace(',', ".");
    if t.is_empty() {
        return None;
    }
    Decimal::from_str_exact(&t).ok().map(fmt_decimal)
}

use std::str::FromStr;

/// Format a stored `YYYY-MM-DD` date string per options. Unparseable input is
/// returned unchanged so we never silently drop a value.
pub fn fmt_date(raw: &str, fmt: DateFmt) -> String {
    match NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d") {
        Ok(d) => match fmt {
            DateFmt::Dmy => d.format("%d.%m.%Y").to_string(),
            DateFmt::Iso => d.format("%Y-%m-%d").to_string(),
        },
        Err(_) => raw.to_string(),
    }
}

/// Format a stored local datetime `YYYY-MM-DDTHH:MM` as `<date> HH:mm`.
pub fn fmt_datetime(raw: &str, fmt: DateFmt) -> String {
    let t = raw.trim();
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M") {
        let d = fmt_date(&dt.format("%Y-%m-%d").to_string(), fmt);
        return format!("{} {}", d, dt.format("%H:%M"));
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S") {
        let d = fmt_date(&dt.format("%Y-%m-%d").to_string(), fmt);
        return format!("{} {}", d, dt.format("%H:%M"));
    }
    if let Ok(d) = NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        return fmt_date(&d.format("%Y-%m-%d").to_string(), fmt);
    }
    t.to_string()
}

/// Digits only for SNILS.
pub fn fmt_snils(raw: &str) -> String {
    raw.chars().filter(|c| c.is_ascii_digit()).collect()
}

/// Lowercase, hyphenated GUID without braces; falls back to trimmed input.
pub fn fmt_guid(raw: &str) -> String {
    crate::domain::ids::normalize_guid(raw).unwrap_or_else(|| raw.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decision_columns_are_107_unique() {
        let c = decisions_columns();
        assert_eq!(c.len(), 107);
        let mut s = std::collections::HashSet::new();
        for x in &c {
            assert!(s.insert(*x), "duplicate column {x}");
        }
        assert_eq!(c[0], "ПоставщикИнформации");
        assert_eq!(c[106], "КоличествоЗаписей");
    }

    #[test]
    fn facts_columns_are_56_unique() {
        let c = facts_columns();
        assert_eq!(c.len(), 56);
        let mut s = std::collections::HashSet::new();
        for x in &c {
            assert!(s.insert(*x), "duplicate column {x}");
        }
    }

    #[test]
    fn decimal_normalization() {
        assert_eq!(normalize_decimal("1530.00").unwrap(), "1530");
        assert_eq!(normalize_decimal("1,03").unwrap(), "1.03");
        assert_eq!(normalize_decimal("3226.290").unwrap(), "3226.29");
        assert!(normalize_decimal("abc").is_none());
    }

    #[test]
    fn date_and_bool_format() {
        assert_eq!(fmt_date("2015-06-05", DateFmt::Dmy), "05.06.2015");
        assert_eq!(fmt_date("2015-06-05", DateFmt::Iso), "2015-06-05");
        assert_eq!(fmt_datetime("2026-09-01T10:00", DateFmt::Dmy), "01.09.2026 10:00");
        assert_eq!(fmt_bool(true), "true");
        assert_eq!(fmt_bool(false), "false");
    }
}
