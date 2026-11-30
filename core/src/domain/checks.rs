use chrono::NaiveDate;
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{AppError, AppResult};

/// SNILS: exactly 11 digits. Check = number formed by the last two digits,
/// computed from the first nine with weights 9..1 (see algorithm below).
pub fn snils_valid(snils: &str) -> bool {
    let d: Vec<u32> = snils.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 11 || snils.chars().any(|c| !c.is_ascii_digit()) {
        return false;
    }
    let mut sum: u32 = (0..9).map(|i| d[i] * (9 - i as u32)).sum();
    if sum > 101 {
        sum %= 101;
    }
    let check = if sum == 100 || sum == 101 { 0 } else { sum };
    let actual = d[9] * 10 + d[10];
    check == actual
}

fn digits(s: &str) -> Option<Vec<u32>> {
    if s.is_empty() || s.chars().any(|c| !c.is_ascii_digit()) {
        return None;
    }
    Some(s.chars().map(|c| c.to_digit(10).unwrap()).collect())
}

pub fn inn_valid(inn: &str) -> bool {
    let d = match digits(inn) { Some(d) => d, None => return false };
    match d.len() {
        10 => {
            let w = [2, 4, 10, 3, 5, 9, 4, 6, 8];
            let s: u32 = (0..9).map(|i| d[i] * w[i]).sum();
            d[9] == s % 11 % 10
        }
        12 => {
            let w1 = [7, 2, 4, 10, 3, 5, 9, 4, 6, 8];
            let s1: u32 = (0..10).map(|i| d[i] * w1[i]).sum();
            if d[10] != s1 % 11 % 10 {
                return false;
            }
            let w2 = [3, 7, 2, 4, 10, 3, 5, 9, 4, 6, 8];
            let s2: u32 = (0..11).map(|i| d[i] * w2[i]).sum();
            d[11] == s2 % 11 % 10
        }
        _ => false,
    }
}

pub fn kpp_valid(kpp: &str) -> bool {
    let b = kpp.as_bytes();
    if b.len() != 9 {
        return false;
    }
    let ok_first = b[..4].iter().all(|c| c.is_ascii_digit());
    let ok_mid = b[4..6].iter().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase());
    let ok_last = b[6..9].iter().all(|c| c.is_ascii_digit());
    ok_first && ok_mid && ok_last
}

pub fn ogrn_valid(ogrn: &str) -> bool {
    let d = match digits(ogrn) { Some(d) => d, None => return false };
    match d.len() {
        13 => {
            let n: u64 = ogrn.parse().unwrap();
            let ctrl = (n / 10) % 11 % 10;
            d[12] as u64 == ctrl
        }
        15 => {
            let n: u64 = ogrn.parse().unwrap();
            let ctrl = (n / 10) % 13 % 10;
            d[14] as u64 == ctrl
        }
        _ => false,
    }
}

pub fn guid_valid(s: &str) -> bool {
    Uuid::parse_str(s.trim().trim_start_matches('{').trim_end_matches('}')).is_ok()
}

pub fn date_valid(s: &str) -> bool {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok()
}

pub fn decimal_valid(s: &str) -> bool {
    Decimal::from_str(&s.trim().replace(',', ".")).is_ok()
}

/// Normalize full name: trim and collapse internal whitespace, preserve case.
pub fn norm_name(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn norm_code(s: &str) -> String {
    s.trim().to_string()
}

pub fn parse_date(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::new("E_DATE", format!("Некорректная дата: {s}")))
}

pub fn require_snils(snils: &str) -> AppResult<()> {
    if !snils_valid(snils) {
        return Err(AppError::new("E_SNILS", format!("Неверный СНИЛС: {snils}"))
            .with_details("Проверьте контрольную сумму: 11 цифр"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snils_known() {
        assert!(snils_valid("11223344595"));
        assert!(snils_valid("00123035457"));
        assert!(!snils_valid("18933690995"));
        assert!(!snils_valid("18955511088"));
        assert!(!snils_valid("1122334459"));
    }

    #[test]
    fn inn_known() {
        assert!(inn_valid("7707083893")); // Sberbank 10-digit
        assert!(inn_valid("500100732259"));
        assert!(!inn_valid("7707083894"));
    }

    #[test]
    fn kpp_ogrn_guid() {
        assert!(kpp_valid("773601001"));
        assert!(!kpp_valid("77360100"));
        assert!(ogrn_valid("1027700132195"));
        assert!(guid_valid("dca8faee-49eb-4967-8c78-a6a3145c0001"));
        assert!(!guid_valid("not-a-guid"));
    }
}
