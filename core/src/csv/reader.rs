use std::path::Path;

use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1251};

use crate::error::AppResult;

/// Decode a CSV byte stream. Government exports are often Windows-1251 or
/// UTF-16 (Excel "Unicode text"), while our own files are UTF-8 with BOM.
pub fn decode_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return UTF_16LE.decode(&bytes[2..]).0.into_owned();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return UTF_16BE.decode(&bytes[2..]).0.into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    // UTF-16 without BOM: lots of zero bytes in one of the byte positions.
    if bytes.len() >= 8 {
        let half = bytes.len() / 2;
        let even_zero = bytes.iter().step_by(2).filter(|b| **b == 0).count();
        let odd_zero = bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
        if odd_zero > half * 7 / 10 {
            return UTF_16LE.decode(bytes).0.into_owned();
        }
        if even_zero > half * 7 / 10 {
            return UTF_16BE.decode(bytes).0.into_owned();
        }
    }
    // Fallback: Windows-1251 (never fails, replaces undefined bytes).
    WINDOWS_1251.decode(bytes).0.into_owned()
}

fn read_text(path: &Path) -> AppResult<String> {
    Ok(decode_bytes(&std::fs::read(path)?))
}

/// Read a CSV file with an explicit separator. Returns (header, rows).
pub fn read_with_separator(path: &Path, separator: u8) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    let text = read_text(path)?;
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(true)
        .flexible(true)
        .from_reader(text.as_bytes());
    let header: Vec<String> = rdr.headers()?.iter().map(|s| s.to_string()).collect();
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec?;
        rows.push(rec.iter().map(|s| s.to_string()).collect());
    }
    Ok((header, rows))
}

/// Detect the delimiter from the header line (`;` vs `,`) and read.
pub fn read_auto(path: &Path) -> AppResult<(Vec<String>, Vec<Vec<String>>)> {
    let sep = detect_separator(path)?;
    read_with_separator(path, sep)
}

pub fn detect_separator(path: &Path) -> AppResult<u8> {
    let text = read_text(path)?;
    let first_line = text.lines().next().unwrap_or("");
    let semi = first_line.matches(';').count();
    let comma = first_line.matches(',').count();
    Ok(if semi > comma { b';' } else { b',' })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_bom() {
        let mut b = vec![0xEF, 0xBB, 0xBF];
        b.extend_from_slice("Код;Наименование".as_bytes());
        assert_eq!(decode_bytes(&b), "Код;Наименование");
    }

    #[test]
    fn decodes_windows_1251() {
        let bytes = WINDOWS_1251.encode("Наименование ЛМСЗ;Код ЛМСЗ").0.into_owned();
        assert!(!std::str::from_utf8(&bytes).is_ok());
        assert_eq!(decode_bytes(&bytes), "Наименование ЛМСЗ;Код ЛМСЗ");
    }

    #[test]
    fn decodes_utf16le_bom() {
        let mut b = vec![0xFF, 0xFE];
        for u in "Код;Наименование".encode_utf16() {
            b.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(decode_bytes(&b), "Код;Наименование");
    }
}
