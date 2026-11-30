use std::path::Path;

use super::excel::{norm_header, read_table_strings};
use crate::error::AppResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RowStatus {
    Accepted,
    Rejected,
    Unknown,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolRow {
    pub raw_index: usize,
    pub record_guid: Option<String>,
    pub decision_number: Option<String>,
    pub snils: Option<String>,
    pub ext_measure_id: Option<String>,
    pub status: RowStatus,
    pub error_text: Option<String>,
    pub ecp_id: Option<String>,
}

impl Default for RowStatus {
    fn default() -> Self { RowStatus::Unknown }
}

#[derive(Debug, Clone, Default)]
pub struct ParsedProtocol {
    pub rows: Vec<ProtocolRow>,
    pub has_status: bool,
}

fn norm_guid(s: &str) -> Option<String> {
    crate::domain::ids::normalize_guid(s)
}

fn classify(s: &str) -> RowStatus {
    let t = s.to_lowercase();
    if t.contains("не принят") || t.contains("не прошел") || t.contains("не прошёл") {
        return RowStatus::Rejected;
    }
    if t.contains("отклон") || t.contains("ошиб") {
        return RowStatus::Rejected;
    }
    if t.contains("принят") || t.contains("успеш") || t.contains("зарегистр") || t.contains("обработан") {
        return RowStatus::Accepted;
    }
    RowStatus::Unknown
}

fn find_col(headers: &[String], aliases: &[&str]) -> Option<usize> {
    for (i, h) in headers.iter().enumerate() {
        let nh = norm_header(h);
        if aliases.iter().any(|a| nh.contains(a)) {
            return Some(i);
        }
    }
    None
}

/// Parse a protocol table (XLSX/CSV) into rows, detecting columns by aliases.
pub fn parse(path: &Path) -> AppResult<ParsedProtocol> {
    let table = read_table_strings(path)?;
    // Locate header row within the first 20 rows.
    let alias_any = [
        "идзаписи", "idзаписи", "идентификаторзаписи", "guid", "номерзаписи",
        "статус", "результат", "статусобработки", "номеррешения", "снилс",
    ];
    let mut header_idx = None;
    for (i, row) in table.iter().take(20).enumerate() {
        let hit = row.iter().any(|c| { let nh = norm_header(c); alias_any.iter().any(|a| nh.contains(a)) });
        if hit { header_idx = Some(i); break; }
    }
    let hi = match header_idx {
        Some(i) => i,
        None => return Ok(ParsedProtocol::default()),
    };
    let headers: Vec<String> = table[hi].iter().map(|s| s.to_string()).collect();
    let c_guid = find_col(&headers, &["идзаписи", "idзаписи", "идентификаторзаписи", "guid", "номерзаписи"]);
    let c_dec = find_col(&headers, &["номеррешения", "номеррешениявнешний"]);
    let c_snils = find_col(&headers, &["снилс"]);
    let c_status = find_col(&headers, &["статус", "результат", "статусобработки"]);
    let c_err = find_col(&headers, &["ошибк", "описаниеошибки", "текстсообщения", "сообщени"]);
    let c_ecp = find_col(&headers, &["идмерыецп", "idмерыецп", "идентификатормеры", "idмеры", "идмеры"]);
    let _ = &c_ecp;

    let mut parsed = ParsedProtocol::default();
    for (ri, row) in table.iter().enumerate().skip(hi + 1) {
        let get = |idx: Option<usize>| -> Option<String> {
            idx.and_then(|i| row.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        };
        let guid = get(c_guid).and_then(|s| norm_guid(&s).or(Some(s)));
        let dec = get(c_dec);
        let snils = get(c_snils).map(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>()).filter(|s| !s.is_empty());
        let status_raw = get(c_status);
        let error_text = get(c_err);
        let ecp_id = get(c_ecp);
        // Skip fully-empty / summary rows (no key and no error).
        if guid.is_none() && dec.is_none() && snils.is_none() && error_text.is_none() {
            continue;
        }
        let status = match status_raw.as_deref() {
            Some(s) => {
                let st = classify(s);
                parsed.has_status = true;
                st
            }
            None => RowStatus::Unknown,
        };
        parsed.rows.push(ProtocolRow {
            raw_index: ri + 1,
            record_guid: guid,
            decision_number: dec,
            snils,
            ext_measure_id: None,
            status,
            error_text,
            ecp_id,
        });
    }
    Ok(parsed)
}
