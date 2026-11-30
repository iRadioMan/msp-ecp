use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};

use crate::error::{AppError, AppResult};

/// Read the first sheet of any supported spreadsheet into raw cells.
pub fn open_rows(path: &Path) -> AppResult<Vec<Vec<Data>>> {
    let mut wb = open_workbook_auto(path)
        .map_err(|e| AppError::new("E_XLSX", format!("Не удалось открыть файл таблицы: {e}")))?;
    let range = wb
        .worksheet_range_at(0)
        .ok_or_else(|| AppError::new("E_XLSX", "В файле нет листов"))?
        .map_err(|e| AppError::new("E_XLSX", format!("Ошибка чтения листа: {e}")))?;
    Ok(range.rows().map(|r| r.to_vec()).collect())
}

pub fn data_to_string(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => if *b { "true".into() } else { "false".into() },
        Data::DateTime(dt) => {
            if let Some(nd) = dt.as_datetime() {
                if nd.time() == chrono::NaiveTime::MIN {
                    nd.date().format("%Y-%m-%d").to_string()
                } else {
                    nd.format("%Y-%m-%d %H:%M:%S").to_string()
                }
            } else {
                String::new()
            }
        }
        Data::DateTimeIso(s) => s.clone(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#ERR:{e:?}"),
    }
}

/// Convert a raw cell to a `YYYY-MM-DD` date string. Handles Excel serials,
/// `dd.MM.yyyy[ H:mm[:ss]]`, `yyyy-MM-dd`.
pub fn data_to_date(d: &Data) -> Option<String> {
    match d {
        Data::DateTime(dt) => dt.as_datetime().map(|nd| nd.date().format("%Y-%m-%d").to_string()),
        Data::DateTimeIso(s) => parse_date_str(s),
        Data::Float(f) => excel_serial_to_date(*f),
        Data::Int(i) => excel_serial_to_date(*i as f64),
        Data::String(s) => parse_date_str(s),
        _ => None,
    }
}

fn excel_serial_to_date(serial: f64) -> Option<String> {
    // Excel epoch 1899-12-30 (accounts for the 1900 leap bug); ODS/1904 handled
    // best-effort by calamine already for xlsx.
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    base.checked_add_signed(chrono::Duration::days(serial as i64))
        .map(|d| d.format("%Y-%m-%d").to_string())
}

pub fn parse_date_str(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() { return None; }
    // Reports use "0" / "00000000" for an absent date.
    if t == "0" || (t.chars().all(|c| c == '0' || c == '-' || c == '.') && t.chars().any(|c| c == '0')) {
        return None;
    }
    for fmt in [
        "%d.%m.%Y", "%Y-%m-%d", "%Y%m%d", "%d.%m.%Y %H:%M", "%d.%m.%Y %H:%M:%S",
        "%Y-%m-%d %H:%M:%S", "%Y%m%d %H:%M:%S", "%Y%m%d%H%M%S", "%d/%m/%Y",
    ] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(t, fmt) {
            return Some(dt.date().format("%Y-%m-%d").to_string());
        }
        if let Ok(d) = chrono::NaiveDate::parse_from_str(t, fmt) {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }
    None
}

pub fn parse_bool(d: &Data) -> Option<bool> {
    match d {
        Data::Bool(b) => Some(*b),
        Data::Float(f) => Some(*f != 0.0),
        Data::Int(i) => Some(*i != 0),
        Data::String(s) => match s.trim().to_lowercase().as_str() {
            "true" | "1" | "истина" | "да" => Some(true),
            "false" | "0" | "ложь" | "нет" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

pub fn parse_number_string(d: &Data) -> Option<String> {
    match d {
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 { Some(format!("{}", *f as i64)) } else { Some(format!("{f}")) }
        }
        Data::Int(i) => Some(i.to_string()),
        Data::String(s) => {
            let t = s.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }
        _ => None,
    }
}

/// Read a CSV or spreadsheet into plain string rows (for protocols).
pub fn read_table_strings(path: &Path) -> AppResult<Vec<Vec<String>>> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext == "csv" {
        let (header, rows) = crate::csv::reader::read_auto(path)?;
        let mut out = vec![header];
        out.extend(rows);
        Ok(out)
    } else {
        let rows = open_rows(path)?;
        Ok(rows.into_iter().map(|r| r.iter().map(data_to_string).collect()).collect())
    }
}



/// Read typed rows from a spreadsheet or CSV file (CSV cells become strings).
pub fn read_rows_data(path: &Path) -> AppResult<Vec<Vec<Data>>> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext == "csv" {
        let table = read_table_strings(path)?;
        Ok(table.into_iter().map(|row| row.into_iter().map(Data::String).collect()).collect())
    } else {
        open_rows(path)
    }
}

/// Normalize a header cell: lowercase, strip spaces/underscores.
pub fn norm_header(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(|c| c.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_report_date_formats() {
        assert_eq!(parse_date_str("20230515").as_deref(), Some("2023-05-15"));
        assert_eq!(parse_date_str("15.05.2023").as_deref(), Some("2023-05-15"));
        assert_eq!(parse_date_str("2023-05-15").as_deref(), Some("2023-05-15"));
        assert_eq!(parse_date_str("0"), None);
        assert_eq!(parse_date_str("00000000"), None);
        assert_eq!(parse_date_str(""), None);
    }
}
