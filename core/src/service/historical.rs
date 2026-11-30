use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use chrono::{Datelike, NaiveDate};
use rusqlite::{params, Row};
use serde::{Deserialize, Serialize};

use crate::csv::decisions::{base_row, build_decision_rows, DecisionExportItem};
use crate::csv::writer::write_package;
use crate::db::{now_utc, Db};
use crate::domain::csv_spec::{decisions_columns, normalize_decimal, CsvOptions};
use crate::domain::ids::{citizen_id, decision_id, external_measure_id, new_guid, new_id};
use crate::domain::models::*;
use crate::domain::{checks, validation};
use crate::error::{AppError, AppResult};
use crate::import::excel::{norm_header, parse_date_str, read_table_strings};

use super::common::require_central;
use super::dictionaries::get_organization;
use super::exports::csv_options;

const COLS: &str = "id,batch_id,group_key,seq,source,snils,last_name,first_name,middle_name,fio_raw,birth_date,lmsz_code,lmsz_name,local_measure_uuid,local_measure_code,local_category_uuid,local_category_code,kmsz_code,onmsz_code,organization_id,form_code,periodicity_code,financing_code,basis_code,unit_code,decision_number,decision_date,doc_type_code,action_type_code,external_measure_id,periods_json,related_json,extra_json,amount_equiv,source_fact_uuid,source_package_uuid,status,missing_json,error_text,created_at,updated_at,source_file";

const HIST_END: &str = "2026-12-15";
const HIST_START: &str = "2023-01-01";

fn default_true() -> bool { true }

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistBatch {
    pub id: String,
    pub created_at: String,
    pub facts_file: Option<String>,
    pub registry_file: Option<String>,
    pub stats_file: Option<String>,
    pub status: String,
    pub row_count: i64,
    pub needs_data: i64,
    pub ready: i64,
    pub exported: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistRow {
    pub id: String,
    pub batch_id: String,
    pub group_key: String,
    pub seq: i64,
    pub source: Option<String>,
    pub snils: Option<String>,
    pub last_name: Option<String>,
    pub first_name: Option<String>,
    pub middle_name: Option<String>,
    pub fio_raw: Option<String>,
    pub birth_date: Option<String>,
    pub lmsz_code: Option<String>,
    pub lmsz_name: Option<String>,
    pub local_measure_uuid: Option<String>,
    pub local_measure_code: Option<String>,
    pub local_category_uuid: Option<String>,
    pub local_category_code: Option<String>,
    pub kmsz_code: Option<String>,
    pub onmsz_code: Option<String>,
    pub organization_id: Option<String>,
    pub form_code: Option<String>,
    pub periodicity_code: Option<String>,
    pub financing_code: Option<String>,
    pub basis_code: Option<String>,
    pub unit_code: Option<String>,
    pub decision_number: Option<String>,
    pub decision_date: Option<String>,
    pub doc_type_code: String,
    pub action_type_code: String,
    pub external_measure_id: Option<String>,
    pub periods: Vec<Period>,
    pub related: Vec<RelatedPerson>,
    pub extra: BTreeMap<String, String>,
    pub amount_equiv: Option<String>,
    pub source_fact_uuid: Option<String>,
    pub source_package_uuid: Option<String>,
    pub status: String,
    pub missing: Vec<String>,
    pub error_text: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub source_file: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HistFilter {
    pub status: Option<String>,
    pub query: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistEnrichOptions {
    #[serde(default = "default_true")]
    pub group: bool,
    pub generate_numbers: bool,
    pub include_terminations: bool,
    pub number_pattern: Option<String>,
}
impl Default for HistEnrichOptions {
    fn default() -> Self {
        Self { group: true, generate_numbers: true, include_terminations: true, number_pattern: None }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HistRowEdit {
    pub id: String,
    pub last_name: Option<String>,
    pub first_name: Option<String>,
    pub middle_name: Option<String>,
    pub birth_date: Option<String>,
    pub organization_id: Option<String>,
    pub kmsz_code: Option<String>,
    pub local_measure_uuid: Option<String>,
    pub local_measure_code: Option<String>,
    pub local_category_uuid: Option<String>,
    pub local_category_code: Option<String>,
    pub form_code: Option<String>,
    pub periodicity_code: Option<String>,
    pub financing_code: Option<String>,
    pub basis_code: Option<String>,
    pub unit_code: Option<String>,
    pub decision_number: Option<String>,
    pub decision_date: Option<String>,
    pub doc_type_code: Option<String>,
    pub action_type_code: Option<String>,
    pub external_measure_id: Option<String>,
    pub reason_code: Option<String>,
    pub periods: Vec<Period>,
    pub related: Vec<RelatedPerson>,
}
impl Default for HistRowEdit {
    fn default() -> Self { Self { id: String::new(), last_name: None, first_name: None, middle_name: None, birth_date: None, organization_id: None, kmsz_code: None, local_measure_uuid: None, local_measure_code: None, local_category_uuid: None, local_category_code: None, form_code: None, periodicity_code: None, financing_code: None, basis_code: None, unit_code: None, decision_number: None, decision_date: None, doc_type_code: None, action_type_code: None, external_measure_id: None, reason_code: None, periods: Vec::new(), related: Vec::new() } }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct HistBulkFill {
    pub organization_id: Option<String>,
    pub kmsz_code: Option<String>,
    pub local_measure_uuid: Option<String>,
    pub local_measure_code: Option<String>,
    pub local_category_uuid: Option<String>,
    pub local_category_code: Option<String>,
    pub form_code: Option<String>,
    pub periodicity_code: Option<String>,
    pub financing_code: Option<String>,
    pub basis_code: Option<String>,
    pub unit_code: Option<String>,
    pub number_pattern: Option<String>,
    pub only_missing: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistImportSummary { pub batch_id: String, pub kind: String, pub imported: usize, pub skipped: usize, pub with_fio: usize }

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistEnrichSummary {
    pub batch_id: String,
    pub rows: usize,
    pub filtered: usize,
    pub with_fio: usize,
    pub assignments: usize,
    pub terminations: usize,
    pub ready: usize,
    pub needs_data: usize,
    pub messages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistExportFile { pub path: String, pub provider_id: String, pub decision_count: usize }

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistExportResult { pub files: Vec<HistExportFile>, pub decision_count: usize, pub package_count: usize }

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HistExportRecord { pub id: String, pub batch_id: String, pub created_at: String, pub decision_count: i64, pub files: Vec<HistExportFile> }

fn opt(v: &Option<String>) -> Option<String> {
    v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
fn blank(v: &Option<String>) -> bool { opt(v).is_none() }
fn blank_val(v: Option<&String>) -> bool { v.map(|s| s.trim().is_empty()).unwrap_or(true) }
fn blank_s(v: &str) -> bool { v.trim().is_empty() }

// ============================================================
// Batches
// ============================================================

pub fn create_batch(db: &Db) -> AppResult<HistBatch> {
    require_central(db)?;
    let id = new_id().to_string();
    let now = now_utc();
    db.pool.get()?.execute(
        "INSERT INTO hist_batches(id,created_at,status) VALUES(?1,?2,'loaded')",
        params![id, now],
    )?;
    get_batch(db, &id)
}

pub fn get_batch(db: &Db, id: &str) -> AppResult<HistBatch> {
    let conn = db.pool.get()?;
    conn.query_row(
        "SELECT b.id,b.created_at,b.facts_file,b.registry_file,b.stats_file,b.status,
                (SELECT count(*) FROM hist_rows r WHERE r.batch_id=b.id),
                (SELECT count(*) FROM hist_rows r WHERE r.batch_id=b.id AND r.status='needs_data'),
                (SELECT count(*) FROM hist_rows r WHERE r.batch_id=b.id AND r.status='ready'),
                (SELECT count(*) FROM hist_rows r WHERE r.batch_id=b.id AND r.status='exported')
         FROM hist_batches b WHERE b.id=?1",
        [id],
        |r| Ok(HistBatch {
            id: r.get(0)?, created_at: r.get(1)?, facts_file: r.get(2)?, registry_file: r.get(3)?,
            stats_file: r.get(4)?, status: r.get(5)?, row_count: r.get(6)?, needs_data: r.get(7)?,
            ready: r.get(8)?, exported: r.get(9)?,
        }),
    ).map_err(|_| AppError::not_found("пакет исторического импорта"))
}

pub fn delete_batch(db: &Db, batch_id: &str) -> AppResult<()> {
    require_central(db)?;
    let mut conn = db.pool.get()?;
    let tx = conn.transaction()?;
    let exists: i64 = tx.query_row("SELECT count(*) FROM hist_batches WHERE id=?1", [batch_id], |r| r.get(0))?;
    if exists == 0 {
        return Err(AppError::not_found("пакет исторического импорта"));
    }
    tx.execute("DELETE FROM hist_exports WHERE batch_id=?1", [batch_id])?;
    tx.execute("DELETE FROM hist_rows WHERE batch_id=?1", [batch_id])?;
    tx.execute("DELETE FROM hist_registry WHERE batch_id=?1", [batch_id])?;
    tx.execute("DELETE FROM hist_batches WHERE id=?1", [batch_id])?;
    tx.commit()?;
    Ok(())
}

pub fn list_batches(db: &Db) -> AppResult<Vec<HistBatch>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT id FROM hist_batches ORDER BY created_at DESC")?;
    let ids: Vec<String> = stmt.query_map([], |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?;
    Ok(ids.iter().filter_map(|id| get_batch(db, id).ok()).collect())
}

// ============================================================
// Source parsing
// ============================================================

#[derive(Debug, Clone, Default)]
struct SourceRow {
    source: String,
    snils: Option<String>,
    fio: Option<String>,
    lmsz_code: Option<String>,
    lmsz_name: Option<String>,
    amount: Option<String>,
    equiv: Option<String>,
    from: Option<String>,
    to: Option<String>,
    decision_date: Option<String>,
    form: Option<String>,
    onmsz: Option<String>,
    kmsz: Option<String>,
    related_fio: Option<String>,
    related_snils: Option<String>,
    fact_uuid: Option<String>,
    package_uuid: Option<String>,
}

fn find_fio_col(headers: &[String]) -> Option<usize> {
    headers.iter().position(|h| {
        let nh = norm_header(h);
        nh.contains("фио") && !nh.contains("лица") && !nh.contains("основан")
    })
}

fn find_col_excl(headers: &[String], needle: &str, exclude: &[&str]) -> Option<usize> {
    headers.iter().position(|h| {
        let nh = norm_header(h);
        nh.contains(needle) && !exclude.iter().any(|e| nh.contains(e))
    })
}

fn find_col(headers: &[String], aliases: &[&str]) -> Option<usize> {
    for (i, h) in headers.iter().enumerate() {
        let nh = norm_header(h);
        if aliases.iter().any(|a| nh == *a) { return Some(i); }
    }
    for (i, h) in headers.iter().enumerate() {
        let nh = norm_header(h);
        if aliases.iter().any(|a| nh.contains(a)) { return Some(i); }
    }
    None
}

fn cell(row: &[String], idx: Option<usize>) -> Option<String> {
    idx.and_then(|i| row.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn date_cell(row: &[String], idx: Option<usize>) -> Option<String> {
    cell(row, idx).and_then(|s| {
        let t = s.trim();
        if t.is_empty()
            || t == "0"
            || (t.chars().all(|c| c == '0' || c == '-' || c == '.') && t.chars().any(|c| c == '0'))
        {
            None
        } else {
            parse_date_str(t).or(Some(t.to_string()))
        }
    })
}

fn num_cell(row: &[String], idx: Option<usize>) -> Option<String> {
    cell(row, idx).map(|s| normalize_decimal(&s).unwrap_or(s))
}

fn split_fio(raw: &str) -> (Option<String>, Option<String>, Option<String>) {
    let parts: Vec<&str> = raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(|s| s.trim().trim_matches(|c| matches!(c, '"' | '\'' | '«' | '»')))
        .filter(|s| !s.is_empty())
        .collect();
    match parts.len() {
        0 => (None, None, None),
        1 => (Some(parts[0].to_string()), None, None),
        2 => (Some(parts[0].to_string()), Some(parts[1].to_string()), None),
        _ => (
            Some(parts[0].to_string()),
            Some(parts[1].to_string()),
            Some(parts[2..].join(" ")),
        ),
    }
}

fn parse_source(path: &Path, kind: &str) -> AppResult<Vec<SourceRow>> {
    let table = read_table_strings(path)?;
    if table.is_empty() { return Err(AppError::validation("Файл пуст")); }
    let headers = &table[0];
    let mut out = Vec::new();

    if kind == "registry" {
        // registry is stored separately; here we only validate the header
        let c_code = find_col(headers, &["кодлмсз"]);
        let c_uuid = find_col(headers, &["идентификаторлмсз"]);
        if c_code.is_none() && c_uuid.is_none() {
            return Err(AppError::validation("В реестре ЛМСЗ не найдены колонки «Код ЛМСЗ»/«Идентификатор ЛМСЗ»"));
        }
        return Ok(out);
    }

    let is_stats = kind == "stats";
    let c_snils = find_col(headers, &["снилсполучателямсз", "снилс"]);
    let c_fio = find_col(headers, &["фиополучателямсз", "фиополучателя"]).or_else(|| find_fio_col(headers));
    let c_last = find_col(headers, &["фамилияполучателя"])
        .or_else(|| find_col_excl(headers, "фамилия", &["лица", "основан", "заявител"]));
    let c_first = find_col(headers, &["имяполучателя"])
        .or_else(|| find_col_excl(headers, "имя", &["лица", "основан", "наимен", "заявител"]));
    let c_middle = find_col(headers, &["отчествополучателя", "отчество"])
        .or_else(|| find_col_excl(headers, "отчество", &["лица", "основан", "заявител"]));
    let c_lmsz_code = find_col(headers, &["кодлмсз"]);
    let c_lmsz_name = find_col(headers, &["наименованиелмсз"]);
    let c_amount = if is_stats { find_col(headers, &["размерназначения"]) } else { find_col(headers, &["сумма"]) };
    let c_equiv = find_col(headers, &["суммаэквивалент"]);
    let c_from = if is_stats { find_col(headers, &["датаначала"]) } else { find_col(headers, &["датаначаладействия"]) };
    let c_to = if is_stats { find_col(headers, &["датаокончания"]) } else { find_col(headers, &["датаокончаниядействия"]) };
    let c_dec_date = find_col(headers, &["датарешения"]);
    let c_form = find_col(headers, &["формапредставления"]);
    let c_onmsz = find_col(headers, &["кодонмсз"]);
    let c_kmsz = find_col(headers, &["кодмерыпокмсз", "кодмсз"]);
    let c_rel_fio = find_col(headers, &["фиолицаоснования"]);
    let c_rel_snils = find_col(headers, &["снилслицаоснования"]);
    let c_fact = find_col(headers, &["внешнийuuidфактаназначения"]);
    let c_pkg = find_col(headers, &["внешнийuuidпакета"]);

    if c_snils.is_none() {
        return Err(AppError::validation("Не найдена колонка СНИЛС"));
    }
    if c_from.is_none() || c_to.is_none() {
        return Err(AppError::validation("Не найдены колонки дат периода"));
    }

    for row in table.iter().skip(1) {
        let snils = cell(row, c_snils).map(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>());
        if snils.as_deref().map(|s| s.is_empty()).unwrap_or(true) { continue; }
        let fio = cell(row, c_fio).or_else(|| {
            let l = cell(row, c_last);
            let f = cell(row, c_first);
            let m = cell(row, c_middle);
            let parts: Vec<String> = [l, f, m].into_iter().flatten().collect();
            if parts.is_empty() { None } else { Some(parts.join(" ")) }
        });
        out.push(SourceRow {
            source: kind.to_string(),
            snils,
            fio,
            lmsz_code: cell(row, c_lmsz_code),
            lmsz_name: cell(row, c_lmsz_name),
            amount: num_cell(row, c_amount),
            equiv: num_cell(row, c_equiv),
            from: date_cell(row, c_from),
            to: date_cell(row, c_to),
            decision_date: date_cell(row, c_dec_date),
            form: cell(row, c_form),
            onmsz: cell(row, c_onmsz),
            kmsz: cell(row, c_kmsz),
            related_fio: cell(row, c_rel_fio),
            related_snils: cell(row, c_rel_snils),
            fact_uuid: cell(row, c_fact),
            package_uuid: cell(row, c_pkg),
        });
    }
    Ok(out)
}

// ---------- registry import ----------

fn import_registry(db: &Db, batch_id: &str, path: &Path) -> AppResult<HistImportSummary> {
    let table = read_table_strings(path)?;
    if table.is_empty() { return Err(AppError::validation("Файл пуст")); }
    let headers = &table[0];
    let c_uuid = find_col(headers, &["идентификаторлмсз"]);
    let c_code = find_col(headers, &["кодлмсз"]);
    let c_name = find_col(headers, &["наименованиелмсз"]);
    let c_kbk = find_col(headers, &["кбк"]);
    let c_cat_uuid = find_col(headers, &["идентификаторлокальнойкатегории"]);
    let c_cat_code = find_col(headers, &["кодлокальнойкатегории"]);
    let c_cat_name = find_col(headers, &["наименованиелокальнойкатегории"]);
    let c_prev = find_col(headers, &["идентификаторыпредыдущихверсийлмсз"]);
    let c_from = find_col(headers, &["датаначаладействиялмсз"]);
    let c_to = find_col(headers, &["датаокончаниядействиялмсз"]);
    if c_uuid.is_none() && c_code.is_none() {
        return Err(AppError::validation("В реестре ЛМСЗ нет колонок «Идентификатор ЛМСЗ»/«Код ЛМСЗ»"));
    }
    let now = now_utc();
    let conn = db.pool.get()?;
    conn.execute("DELETE FROM hist_registry WHERE batch_id=?1", [batch_id])?;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    for row in table.iter().skip(1) {
        let code = cell(row, c_code);
        let uuid = cell(row, c_uuid);
        if code.is_none() && uuid.is_none() { skipped += 1; continue; }
        conn.execute(
            "INSERT INTO hist_registry(id,batch_id,lmsz_uuid,lmsz_code,lmsz_name,kbk,category_uuid,category_code,category_name,previous_ids,active_from,active_to) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![new_id().to_string(), batch_id, uuid, code, cell(row, c_name), cell(row, c_kbk), cell(row, c_cat_uuid), cell(row, c_cat_code), cell(row, c_cat_name), cell(row, c_prev), date_cell(row, c_from), date_cell(row, c_to)],
        )?;
        imported += 1;
    }
    conn.execute("UPDATE hist_batches SET registry_file=?2 WHERE id=?1", params![batch_id, path.to_string_lossy().to_string()])?;
    let _ = now;
    Ok(HistImportSummary { batch_id: batch_id.to_string(), kind: "registry".into(), imported, skipped, with_fio: 0 })
}

fn import_rows(db: &Db, batch_id: &str, path: &Path, kind: &str) -> AppResult<HistImportSummary> {
    let rows = parse_source(path, kind)?;
    let now = now_utc();
    let conn = db.pool.get()?;
    let file_label = path.to_string_lossy().to_string();
    conn.execute(
        "DELETE FROM hist_rows WHERE batch_id=?1 AND source=?2 AND source_file=?3",
        params![batch_id, kind, file_label],
    )?;
    let mut imported = 0usize;
    let mut skipped = 0usize;
    let mut with_fio = 0usize;
    for row in rows {
        if row.from.as_deref().map(|d| d < HIST_START).unwrap_or(true) {
            skipped += 1;
            continue;
        }
        if row.fio.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) { with_fio += 1; }
        let id = new_id().to_string();
        let mut periods = Vec::new();
        if let Some(from) = row.from.clone() {
            periods.push(Period {
                v: 1,
                date_from: from,
                date_to: row.to.clone(),
                amount: row.amount.clone(),
                unit_code: None,
                monetary_equivalent: row.equiv.clone(),
                monetization: None,
                comment: None,
                content: None,
            });
        }
        let period_json = serde_json::to_string(&periods)?;
        let related = match (&row.related_snils, &row.related_fio) {
            (Some(sn), Some(fio)) => {
                let (l, f, m) = split_fio(fio);
                vec![RelatedPerson { v: 1, snils: sn.into(), last_name: l.unwrap_or_default(), first_name: f.unwrap_or_default(), middle_name: m, birth_date: None, birth_day: None, birth_month: None, birth_year: None }]
            }
            _ => vec![],
        };
        let related_json = serde_json::to_string(&related)?;
        conn.execute(
            "INSERT INTO hist_rows(id,batch_id,group_key,seq,source,snils,fio_raw,lmsz_code,lmsz_name,kmsz_code,onmsz_code,form_code,decision_date,periods_json,related_json,amount_equiv,source_fact_uuid,source_package_uuid,doc_type_code,action_type_code,status,missing_json,extra_json,created_at,updated_at,source_file) VALUES(?1,?2,?1,0,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,'3','1','needs_data','[]','{}',?17,?17,?18)",
            params![id, batch_id, row.source, row.snils, row.fio, row.lmsz_code, row.lmsz_name, row.kmsz, row.onmsz, row.form, row.decision_date, period_json, related_json, row.equiv, row.fact_uuid, row.package_uuid, now, file_label],
        )?;
        imported += 1;
    }
    let col = if kind == "facts" { "facts_file" } else { "stats_file" };
    conn.execute(&format!("UPDATE hist_batches SET {col}=?2 WHERE id=?1"), params![batch_id, path.to_string_lossy().to_string()])?;
    Ok(HistImportSummary { batch_id: batch_id.to_string(), kind: kind.to_string(), imported, skipped, with_fio })
}

fn detect_kind(path: &Path) -> AppResult<&'static str> {
    let table = read_table_strings(path)?;
    if table.is_empty() { return Err(AppError::validation("Файл пуст")); }
    let hs: Vec<String> = table[0].iter().map(|h| norm_header(h)).collect();
    let has = |a: &str| hs.iter().any(|h| h.contains(a));
    if has("идентификаторлмсз") || (has("кодлмсз") && !has("снилс")) { return Ok("registry"); }
    let is_facts = has("формапредставления")
        || has("кодмерыпокмсз")
        || (has("кодонмсз") && has("наименованиелмсз"));
    if is_facts { return Ok("facts"); }
    let recipient_fio = hs.iter().any(|h| h.contains("фио") && !h.contains("лица") && !h.contains("основан"));
    if recipient_fio || has("фиополучателя") || has("размерназначения") || has("внешнийuuidфактаназначения") || has("суммаэквивалент") {
        return Ok("stats");
    }
    Ok("facts")
}

pub fn import_file(db: &Db, batch_id: &str, kind: &str, path: &Path) -> AppResult<HistImportSummary> {
    require_central(db)?;
    let _ = get_batch(db, batch_id)?;
    let detected = detect_kind(path)?;
    let actual: &str = if kind == "registry" {
        if detected != "registry" {
            return Err(AppError::validation("Файл не похож на реестр ЛМСЗ: нет колонок «Идентификатор ЛМСЗ»/«Код ЛМСЗ»"));
        }
        "registry"
    } else {
        detected
    };
    match actual {
        "registry" => import_registry(db, batch_id, path),
        "facts" | "stats" => import_rows(db, batch_id, path, actual),
        other => Err(AppError::validation(format!("Неизвестный источник: {other}"))),
    }
}

// ============================================================
// Row mapping / persistence
// ============================================================

fn map_row(r: &Row) -> rusqlite::Result<HistRow> {
    let pj: String = r.get(30)?;
    let rj: String = r.get(31)?;
    let ej: String = r.get(32)?;
    let mj: String = r.get(37)?;
    Ok(HistRow {
        id: r.get(0)?, batch_id: r.get(1)?, group_key: r.get(2)?, seq: r.get(3)?, source: r.get(4)?,
        snils: r.get(5)?, last_name: r.get(6)?, first_name: r.get(7)?, middle_name: r.get(8)?, fio_raw: r.get(9)?,
        birth_date: r.get(10)?, lmsz_code: r.get(11)?, lmsz_name: r.get(12)?,
        local_measure_uuid: r.get(13)?, local_measure_code: r.get(14)?, local_category_uuid: r.get(15)?, local_category_code: r.get(16)?,
        kmsz_code: r.get(17)?, onmsz_code: r.get(18)?, organization_id: r.get(19)?,
        form_code: r.get(20)?, periodicity_code: r.get(21)?, financing_code: r.get(22)?, basis_code: r.get(23)?, unit_code: r.get(24)?,
        decision_number: r.get(25)?, decision_date: r.get(26)?, doc_type_code: r.get(27)?, action_type_code: r.get(28)?,
        external_measure_id: r.get(29)?,
        periods: serde_json::from_str(&pj).unwrap_or_default(),
        related: serde_json::from_str(&rj).unwrap_or_default(),
        extra: serde_json::from_str(&ej).unwrap_or_default(),
        amount_equiv: r.get(33)?, source_fact_uuid: r.get(34)?, source_package_uuid: r.get(35)?,
        status: r.get(36)?,
        missing: serde_json::from_str(&mj).unwrap_or_default(),
        error_text: r.get(38)?, created_at: r.get(39)?, updated_at: r.get(40)?,
        source_file: r.get(41)?,
    })
}

pub fn list_rows(db: &Db, batch_id: &str, f: &HistFilter) -> AppResult<Vec<HistRow>> {
    let conn = db.pool.get()?;
    let mut sql = format!("SELECT {COLS} FROM hist_rows WHERE batch_id=?1");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(batch_id.to_string())];
    let mut n = 1;
    if let Some(st) = f.status.as_ref().filter(|s| !s.is_empty()) {
        n += 1; sql.push_str(&format!(" AND status=?{n}")); args.push(Box::new(st.clone()));
    }
    if let Some(q) = f.query.as_ref().filter(|s| !s.is_empty()) {
        n += 1; sql.push_str(&format!(" AND (snils LIKE ?{n} OR last_name LIKE ?{n} OR first_name LIKE ?{n} OR lmsz_name LIKE ?{n})"));
        args.push(Box::new(format!("%{}%", q.trim())));
    }
    n += 1; sql.push_str(&format!(" ORDER BY seq LIMIT ?{n}")); args.push(Box::new(f.limit.unwrap_or(2000)));
    sql.push_str(&format!(" OFFSET {}", f.offset.unwrap_or(0).max(0)));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter().map(|b| b.as_ref())), map_row)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn save_row(db: &Db, row: &HistRow) -> AppResult<()> {
    db.pool.get()?.execute(
        "UPDATE hist_rows SET snils=?2,last_name=?3,first_name=?4,middle_name=?5,birth_date=?6,lmsz_code=?7,lmsz_name=?8,local_measure_uuid=?9,local_measure_code=?10,local_category_uuid=?11,local_category_code=?12,kmsz_code=?13,organization_id=?14,form_code=?15,periodicity_code=?16,financing_code=?17,basis_code=?18,unit_code=?19,decision_number=?20,decision_date=?21,doc_type_code=?22,action_type_code=?23,external_measure_id=?24,periods_json=?25,related_json=?26,extra_json=?27,status=?28,missing_json=?29,error_text=?30,updated_at=?31 WHERE id=?1",
        params![row.id, row.snils, row.last_name, row.first_name, row.middle_name, row.birth_date, row.lmsz_code, row.lmsz_name, row.local_measure_uuid, row.local_measure_code, row.local_category_uuid, row.local_category_code, row.kmsz_code, row.organization_id, row.form_code, row.periodicity_code, row.financing_code, row.basis_code, row.unit_code, row.decision_number, row.decision_date, row.doc_type_code, row.action_type_code, row.external_measure_id, serde_json::to_string(&row.periods)?, serde_json::to_string(&row.related)?, serde_json::to_string(&row.extra)?, row.status, serde_json::to_string(&row.missing)?, row.error_text, row.updated_at],
    )?;
    Ok(())
}

fn fill_period_units(row: &mut HistRow) {
    if let Some(u) = row.unit_code.clone() {
        for p in row.periods.iter_mut() {
            if p.unit_code.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
                p.unit_code = Some(u.clone());
            }
        }
    }
}

fn recalc(row: &mut HistRow) {
    if blank(&row.last_name) || blank(&row.first_name) {
        if let Some(raw) = row.fio_raw.as_deref().filter(|s| !s.trim().is_empty()) {
            let (l, f, m) = split_fio(raw);
            if blank(&row.last_name) { row.last_name = l; }
            if blank(&row.first_name) { row.first_name = f; }
            if blank(&row.middle_name) { row.middle_name = m; }
        }
    }
    let mut missing: Vec<String> = Vec::new();
    if row.snils.as_deref().map(|s| !checks::snils_valid(s)).unwrap_or(true) { missing.push("СНИЛС получателя".into()); }
    if blank(&row.last_name) || blank(&row.first_name) { missing.push("ФИО получателя".into()); }
    if blank(&row.birth_date) { missing.push("Дата рождения получателя".into()); }
    if blank(&row.organization_id) { missing.push("ОНМСЗ".into()); }
    if blank(&row.kmsz_code) { missing.push("КодМСЗ (КМСЗ)".into()); }
    if blank(&row.local_measure_uuid) || blank(&row.local_measure_code) { missing.push("ЛМСЗ (UUID/код)".into()); }
    if blank(&row.local_category_uuid) || blank(&row.local_category_code) { missing.push("Локальная категория".into()); }
    if blank(&row.form_code) { missing.push("Форма предоставления".into()); }
    if blank(&row.periodicity_code) { missing.push("Периодичность".into()); }
    if blank(&row.financing_code) { missing.push("Источник финансирования".into()); }
    if blank(&row.basis_code) { missing.push("Основание решения".into()); }
    if blank(&row.unit_code) { missing.push("ОКЕИ".into()); }
    if blank(&row.decision_number) { missing.push("Номер решения".into()); }
    if blank(&row.decision_date) { missing.push("Дата решения".into()); }

    for rp in &row.related {
        if !checks::snils_valid(&rp.snils) { missing.push("СНИЛС связанного лица".into()); }
        if rp.birth_date.is_none() && rp.birth_year.is_none() { missing.push("Дата рождения связанного лица".into()); }
    }

    if row.doc_type_code == "3" {
        if row.periods.is_empty() {
            missing.push("Периоды".into());
        } else {
            for p in &row.periods {
                if p.date_from.trim().is_empty() || opt(&p.amount).is_none() {
                    missing.push("Периоды: дата/сумма".into());
                    break;
                }
            }
        }
        if matches!(row.form_code.as_deref(), Some("5") | Some("7")) && blank(&row.external_measure_id) {
            missing.push("UUID меры для ЭС".into());
        }
    } else if row.doc_type_code == "5" || row.doc_type_code == "6" {
        if blank_val(row.extra.get("Решение_СведенияОПриостПрекращ_ДатаПриостПрекращ")) {
            missing.push("Дата прекращения/приостановления".into());
        }
        if blank_val(row.extra.get("Решение_СведенияОПриостПрекращ_ПричинаПрекращПриост")) {
            missing.push("Причина прекращения/приостановления".into());
        }
    }
    missing.dedup();
    row.missing = missing;
    row.status = if row.missing.is_empty() && row.error_text.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
        "ready".into()
    } else {
        "needs_data".into()
    };
}

fn apply_opt(dst: &mut Option<String>, src: &Option<String>) {
    if let Some(v) = src {
        *dst = opt(&Some(v.clone()));
    }
}

pub fn update_row(db: &Db, input: &HistRowEdit) -> AppResult<HistRow> {
    let conn = db.pool.get()?;
    let mut row: HistRow = conn.query_row(
        &format!("SELECT {COLS} FROM hist_rows WHERE id=?1"), [&input.id], map_row,
    ).map_err(|_| AppError::not_found("строка исторического импорта"))?;
    if row.status == "exported" {
        return Err(AppError::conflict("Строка уже выгружена; изменение запрещено"));
    }
    apply_opt(&mut row.last_name, &input.last_name);
    apply_opt(&mut row.first_name, &input.first_name);
    apply_opt(&mut row.middle_name, &input.middle_name);
    apply_opt(&mut row.birth_date, &input.birth_date);
    apply_opt(&mut row.organization_id, &input.organization_id);
    apply_opt(&mut row.kmsz_code, &input.kmsz_code);
    apply_opt(&mut row.local_measure_uuid, &input.local_measure_uuid);
    apply_opt(&mut row.local_measure_code, &input.local_measure_code);
    apply_opt(&mut row.local_category_uuid, &input.local_category_uuid);
    apply_opt(&mut row.local_category_code, &input.local_category_code);
    apply_opt(&mut row.form_code, &input.form_code);
    apply_opt(&mut row.periodicity_code, &input.periodicity_code);
    apply_opt(&mut row.financing_code, &input.financing_code);
    apply_opt(&mut row.basis_code, &input.basis_code);
    apply_opt(&mut row.unit_code, &input.unit_code);
    apply_opt(&mut row.decision_number, &input.decision_number);
    apply_opt(&mut row.decision_date, &input.decision_date);
    if let Some(dt) = input.doc_type_code.as_deref().filter(|s| matches!(*s, "3" | "5" | "6")) {
        row.doc_type_code = dt.to_string();
        row.action_type_code = match dt { "3" => "1", "5" => "3", _ => "4" }.to_string();
    }
    apply_opt(&mut row.external_measure_id, &input.external_measure_id);
    if !input.periods.is_empty() {
        row.periods = input.periods.clone();
    }
    if !input.related.is_empty() {
        row.related = input.related.clone();
    }
    if row.doc_type_code == "5" || row.doc_type_code == "6" {
        if let Some(d) = row.periods.first().and_then(|p| p.date_to.clone()) {
            row.extra.insert("Решение_СведенияОПриостПрекращ_ДатаПриостПрекращ".into(), d);
        }
        if let Some(reason) = input.reason_code.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
            row.extra.insert("Решение_СведенияОПриостПрекращ_ПричинаПрекращПриост".into(), reason.to_string());
        }
    }
    row.error_text = None;
    row.updated_at = now_utc();
    fill_period_units(&mut row);
    recalc(&mut row);
    save_row(db, &row)?;
    Ok(row)
}

fn apply_fill(row: &mut HistRow, patch: &HistBulkFill, only_missing: bool) {
    macro_rules! set {
        ($field:expr, $val:expr) => {{
            if let Some(x) = $val.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                if !only_missing || blank(&$field) { $field = Some(x.to_string()); }
            }
        }};
    }
    set!(row.organization_id, patch.organization_id);
    set!(row.kmsz_code, patch.kmsz_code);
    set!(row.local_measure_uuid, patch.local_measure_uuid);
    set!(row.local_measure_code, patch.local_measure_code);
    set!(row.local_category_uuid, patch.local_category_uuid);
    set!(row.local_category_code, patch.local_category_code);
    set!(row.form_code, patch.form_code);
    set!(row.periodicity_code, patch.periodicity_code);
    set!(row.financing_code, patch.financing_code);
    set!(row.basis_code, patch.basis_code);
    set!(row.unit_code, patch.unit_code);
    if row.unit_code.is_none() {
        row.unit_code = match row.form_code.as_deref() {
            Some("1") => Some("383".into()),
            Some("2") => Some("796".into()),
            Some("3") => Some("744".into()),
            _ => None,
        };
    }
}

fn format_number(pattern: &str, seq: i64, org_code: &str, date: &str, batch_short: &str) -> String {
    let year = NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|d| d.year()).unwrap_or(0);
    let month = NaiveDate::parse_from_str(date, "%Y-%m-%d").map(|d| d.month()).unwrap_or(0);
    let mut s = pattern.to_string();
    s = s.replace("{org_code}", org_code);
    s = s.replace("{batch}", batch_short);
    s = s.replace("{year}", &year.to_string());
    s = s.replace("{month}", &format!("{month:02}"));
    // {seq:N} and {seq}
    while let Some(pos) = s.find("{seq:") {
        if let Some(end) = s[pos..].find('}') {
            let inner = &s[pos + 5..pos + end];
            let width: usize = inner.parse().unwrap_or(0);
            let repl = if width > 0 { format!("{seq:0width$}") } else { seq.to_string() };
            s.replace_range(pos..pos + end + 1, &repl);
        } else { break; }
    }
    s.replace("{seq}", &seq.to_string())
}


pub fn bulk_fill(db: &Db, batch_id: &str, patch: &HistBulkFill) -> AppResult<usize> {
    let rows = list_rows(db, batch_id, &HistFilter { limit: Some(100000), ..Default::default() })?;
    let organizations = super::dictionaries::list_organizations(db)?;
    let org_codes: HashMap<String, String> = organizations.iter().map(|o| {
        (o.id.clone(), o.ecp_onmsz_id.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| o.provider_id.clone()))
    }).collect();
    let mut n = 0usize;
    for mut row in rows {
        if row.status == "exported" { continue; }
        apply_fill(&mut row, patch, patch.only_missing);
        if let Some(pat) = patch.number_pattern.as_ref().filter(|s| !s.trim().is_empty()) {
            if !patch.only_missing || blank(&row.decision_number) {
                let code = row.organization_id.as_deref().and_then(|id| org_codes.get(id).cloned()).unwrap_or_else(|| "X".into());
                let batch_short = &batch_id[..8.min(batch_id.len())];
                let mut num = format_number(pat, row.seq.max(1), &code, row.decision_date.as_deref().unwrap_or(""), batch_short);
                if (row.doc_type_code == "5" || row.doc_type_code == "6") && !num.ends_with("-P") { num.push_str("-P"); }
                row.decision_number = Some(num);
            }
        }
        row.updated_at = now_utc();
        fill_period_units(&mut row);
        recalc(&mut row);
        save_row(db, &row)?;
        n += 1;
    }
    Ok(n)
}

// ============================================================
// Enrich / group
// ============================================================

#[derive(Debug, Clone, Default)]
struct RegistryEntry {
    lmsz_uuid: Option<String>,
    lmsz_code: Option<String>,
    lmsz_name: Option<String>,
    category_uuid: Option<String>,
    category_code: Option<String>,
    previous_ids: Option<String>,
}

fn load_registry(db: &Db, batch_id: &str) -> AppResult<Vec<RegistryEntry>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT lmsz_uuid,lmsz_code,lmsz_name,category_uuid,category_code,previous_ids FROM hist_registry WHERE batch_id=?1")?;
    let rows = stmt.query_map([batch_id], |r| Ok(RegistryEntry {
        lmsz_uuid: r.get(0)?, lmsz_code: r.get(1)?, lmsz_name: r.get(2)?,
        category_uuid: r.get(3)?, category_code: r.get(4)?, previous_ids: r.get(5)?,
    }))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn norm_text(s: &str) -> String {
    s.to_lowercase()
        .replace('ё', "е")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn norm_code(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

fn build_registry_index(entries: &[RegistryEntry]) -> HashMap<String, usize> {
    let mut idx = HashMap::new();
    for (i, e) in entries.iter().enumerate() {
        for v in [e.lmsz_code.as_deref(), e.lmsz_uuid.as_deref()] {
            if let Some(x) = v {
                let k = norm_code(x);
                if !k.is_empty() { idx.entry(k).or_insert(i); }
            }
        }
        if let Some(n) = e.lmsz_name.as_deref() {
            let k = norm_text(n);
            if !k.is_empty() { idx.entry(k).or_insert(i); }
        }
        if let Some(p) = e.previous_ids.as_deref() {
            for part in p.split(|c: char| c == ';' || c == ',' || c.is_whitespace()) {
                let k = norm_code(part);
                if !k.is_empty() { idx.entry(k).or_insert(i); }
            }
        }
    }
    idx
}

/// Resolve an LMSZ entry by code/UUID first, then by normalized name, then by
/// containment (registry names and export names often differ by quotes/words).
fn resolve_registry(entries: &[RegistryEntry], idx: &HashMap<String, usize>, code: Option<&str>, name: Option<&str>) -> Option<usize> {
    if let Some(c) = code {
        let k = norm_code(c);
        if !k.is_empty() {
            if let Some(&i) = idx.get(&k) { return Some(i); }
            // The statistics report may carry a short local code (e.g. 0465)
            // while the registry uses the full 13-digit LMSZ code.
            if (3..=6).contains(&k.len()) {
                let mut found: Option<usize> = None;
                let mut count = 0usize;
                for (i, e) in entries.iter().enumerate() {
                    if let Some(ec) = e.lmsz_code.as_deref().map(norm_code) {
                        if ec.len() > k.len() && ec.ends_with(&k) {
                            count += 1;
                            found = Some(i);
                        }
                    }
                }
                if count == 1 { return found; }
            }
        }
    }
    if let Some(n) = name {
        let k = norm_text(n);
        if !k.is_empty() {
            if let Some(&i) = idx.get(&k) { return Some(i); }
        }
        if k.len() >= 6 {
            let mut best: Option<usize> = None;
            let mut best_score = usize::MAX;
            for (i, e) in entries.iter().enumerate() {
                if let Some(en) = e.lmsz_name.as_deref().map(norm_text) {
                    if en.len() >= 6 && (en.contains(&k) || k.contains(&en)) {
                        let score = en.len().abs_diff(k.len());
                        if score < best_score { best = Some(i); best_score = score; }
                    }
                }
            }
            if best.is_some() { return best; }
        }
    }
    None
}


#[derive(Clone, Default, PartialEq)]
struct FactVal {
    form: Option<String>,
    onmsz: Option<String>,
    kmsz: Option<String>,
    lmsz_name: Option<String>,
}
#[derive(Clone, Default, PartialEq)]
struct StatVal {
    last_name: Option<String>,
    first_name: Option<String>,
    middle_name: Option<String>,
    related: Vec<RelatedPerson>,
    equiv: Option<String>,
    lmsz_code: Option<String>,
    lmsz_name: Option<String>,
}

type K3 = (String, String, String);
type K4 = (String, String, String, String);

fn period_keys(r: &HistRow) -> Option<(K3, Option<K4>)> {
    let p = r.periods.first()?;
    let snils = r.snils.clone().unwrap_or_default();
    let from = p.date_from.trim().to_string();
    let to = p.date_to.clone().unwrap_or_default().trim().to_string();
    let k3 = (snils.clone(), from.clone(), to.clone());
    let k4 = p.amount.as_deref().and_then(|a| normalize_decimal(a)).map(|a| (snils, from, to, a));
    Some((k3, k4))
}

fn fill_opt(dst: &mut Option<String>, src: &Option<String>) {
    if blank(dst) {
        *dst = opt(src);
    }
}

fn max_opt(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(x), Some(y)) => Some(if x >= y { x } else { y }),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

/// Merge a period into a group, de-duplicating identical observations and
/// extending open/closed dates from different sources.
fn merge_period(target: &mut Vec<Period>, p: &Period, warn: &mut Option<String>) {
    if let Some(ex) = target.iter_mut().find(|x| x.date_from == p.date_from && x.date_to == p.date_to) {
        if opt(&ex.amount).is_none() {
            ex.amount = p.amount.clone();
        } else if opt(&p.amount).is_some() && ex.amount != p.amount {
            *warn = Some("разные суммы за один и тот же период — проверьте".into());
        }
        if opt(&ex.monetary_equivalent).is_none() { ex.monetary_equivalent = p.monetary_equivalent.clone(); }
        if opt(&ex.unit_code).is_none() { ex.unit_code = p.unit_code.clone(); }
        return;
    }
    if let Some(ex) = target.iter_mut().find(|x| {
        x.date_from == p.date_from && x.amount == p.amount && x.unit_code == p.unit_code
    }) {
        ex.date_to = max_opt(ex.date_to.clone(), p.date_to.clone());
        if opt(&ex.monetary_equivalent).is_none() { ex.monetary_equivalent = p.monetary_equivalent.clone(); }
        return;
    }
    target.push(p.clone());
}


pub fn enrich(db: &Db, batch_id: &str, opts: &HistEnrichOptions) -> AppResult<HistEnrichSummary> {
    require_central(db)?;
    let _ = get_batch(db, batch_id)?;
    let registry = load_registry(db, batch_id)?;
    let reg_idx = build_registry_index(&registry);
    let mut rows = list_rows(db, batch_id, &HistFilter { limit: Some(200000), ..Default::default() })?;

    // Split ФИО before building cross-source indexes: reports carry the only ФИО.
    for r in rows.iter_mut() {
        if r.last_name.is_none() || r.first_name.is_none() {
            if let Some(raw) = r.fio_raw.as_deref().filter(|s| !s.trim().is_empty()) {
                let (l, f, m) = split_fio(raw);
                if r.last_name.is_none() { r.last_name = l; }
                if r.first_name.is_none() { r.first_name = f; }
                if r.middle_name.is_none() { r.middle_name = m; }
            }
        }
    }

    // Cross-source indexes: SNILS + period, and SNILS + period + amount.
    let mut facts3: HashMap<K3, FactVal> = HashMap::new();
    let mut facts4: HashMap<K4, FactVal> = HashMap::new();
    let mut stats3: HashMap<K3, StatVal> = HashMap::new();
    let mut stats4: HashMap<K4, StatVal> = HashMap::new();
    let mut facts3_dup: HashSet<K3> = HashSet::new();
    let mut facts4_dup: HashSet<K4> = HashSet::new();
    let mut stats3_dup: HashSet<K3> = HashSet::new();
    let mut stats4_dup: HashSet<K4> = HashSet::new();
    for r in &rows {
        let Some((k3, k4)) = period_keys(r) else { continue };
        match r.source.as_deref() {
            Some("facts") => {
                let v = FactVal {
                    form: r.form_code.clone(),
                    onmsz: r.onmsz_code.clone(),
                    kmsz: r.kmsz_code.clone(),
                    lmsz_name: r.lmsz_name.clone(),
                };
                match facts3.get(&k3) {
                    Some(old) if old == &v => {}
                    Some(_) => { facts3_dup.insert(k3); }
                    None => { facts3.insert(k3, v.clone()); }
                }
                if let Some(k4) = k4 {
                    match facts4.get(&k4) {
                        Some(old) if old == &v => {}
                        Some(_) => { facts4_dup.insert(k4); }
                        None => { facts4.insert(k4, v); }
                    }
                }
            }
            Some("stats") => {
                let v = StatVal {
                    last_name: r.last_name.clone(),
                    first_name: r.first_name.clone(),
                    middle_name: r.middle_name.clone(),
                    related: r.related.clone(),
                    equiv: r.amount_equiv.clone(),
                    lmsz_code: r.lmsz_code.clone(),
                    lmsz_name: r.lmsz_name.clone(),
                };
                match stats3.get(&k3) {
                    Some(old) if old == &v => {}
                    Some(_) => { stats3_dup.insert(k3); }
                    None => { stats3.insert(k3, v.clone()); }
                }
                if let Some(k4) = k4 {
                    match stats4.get(&k4) {
                        Some(old) if old == &v => {}
                        Some(_) => { stats4_dup.insert(k4); }
                        None => { stats4.insert(k4, v); }
                    }
                }
            }
            _ => {}
        }
    }

    let organizations = super::dictionaries::list_organizations(db)?;
    let org_codes: HashMap<String, String> = organizations.iter().map(|o| {
        (o.id.clone(), o.ecp_onmsz_id.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| o.provider_id.clone()))
    }).collect();

    for r in rows.iter_mut() {
        let keys = period_keys(r);
        if r.source.as_deref() == Some("stats") {
            if let Some((k3, k4)) = keys.as_ref() {
                let fv = k4.as_ref()
                    .filter(|k| !facts4_dup.contains(*k))
                    .and_then(|k| facts4.get(k))
                    .or_else(|| if facts3_dup.contains(k3) { None } else { facts3.get(k3) });
                if let Some(v) = fv {
                    if r.form_code.is_none() { r.form_code = v.form.clone(); }
                    if r.onmsz_code.is_none() { r.onmsz_code = v.onmsz.clone(); }
                    if r.kmsz_code.is_none() { r.kmsz_code = v.kmsz.clone(); }
                    if r.lmsz_name.is_none() { r.lmsz_name = v.lmsz_name.clone(); }
                }
            }
        }
        if r.source.as_deref() == Some("facts") {
            if let Some((k3, k4)) = keys.as_ref() {
                let sv = k4.as_ref()
                    .filter(|k| !stats4_dup.contains(*k))
                    .and_then(|k| stats4.get(k))
                    .or_else(|| if stats3_dup.contains(k3) { None } else { stats3.get(k3) });
                if let Some(v) = sv {
                    if r.last_name.is_none() { r.last_name = v.last_name.clone(); }
                    if r.first_name.is_none() { r.first_name = v.first_name.clone(); }
                    if r.middle_name.is_none() { r.middle_name = v.middle_name.clone(); }
                    if r.related.is_empty() && !v.related.is_empty() { r.related = v.related.clone(); }
                    if r.amount_equiv.is_none() { r.amount_equiv = v.equiv.clone(); }
                    if r.lmsz_code.is_none() { r.lmsz_code = v.lmsz_code.clone(); }
                    if r.lmsz_name.is_none() { r.lmsz_name = v.lmsz_name.clone(); }
                }
            }
        }

        // Registry resolution by code/UUID, then normalized name/containment.
        if let Some(i) = resolve_registry(&registry, &reg_idx, r.lmsz_code.as_deref(), r.lmsz_name.as_deref()) {
            let e = &registry[i];
            if r.local_measure_uuid.is_none() { r.local_measure_uuid = e.lmsz_uuid.clone(); }
            if r.local_measure_code.is_none() { r.local_measure_code = e.lmsz_code.clone(); }
            if r.local_category_uuid.is_none() { r.local_category_uuid = e.category_uuid.clone(); }
            if r.local_category_code.is_none() { r.local_category_code = e.category_code.clone(); }
            if r.lmsz_code.is_none() { r.lmsz_code = e.lmsz_code.clone(); }
            if r.lmsz_name.is_none() { r.lmsz_name = e.lmsz_name.clone(); }
        }
        if r.organization_id.is_none() {
            if let Some(code) = r.onmsz_code.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty()) {
                if let Some(o) = organizations.iter().find(|o| (o.ecp_onmsz_id.as_deref() == Some(code) || o.provider_id == code)) {
                    r.organization_id = Some(o.id.clone());
                }
            }
        }
        if r.unit_code.is_none() {
            r.unit_code = match r.form_code.as_deref() {
                Some("1") => Some("383".into()),
                Some("2") => Some("796".into()),
                Some("3") => Some("744".into()),
                _ => None,
            };
        }
    }

    // Drop everything before the historical window start.
    for r in rows.iter_mut() {
        r.periods.retain(|p| p.date_from.trim() >= HIST_START);
    }
    let before = rows.len();
    rows.retain(|r| !r.periods.is_empty());
    let filtered = before - rows.len();

    // Group by SNILS + ОНМСЗ + measure: one historical assignment per measure.
    let mut groups: BTreeMap<String, Vec<HistRow>> = BTreeMap::new();
    if opts.group {
        for r in rows {
            let measure = r.lmsz_code.as_deref().or(r.lmsz_name.as_deref()).map(norm_text).unwrap_or_default();
            // A resolved LMSZ code is unique, so it alone identifies the measure;
            // otherwise fall back to ОНМСЗ + normalized name.
            let key = if measure.is_empty() {
                format!("u|{}", r.id)
            } else if r.lmsz_code.is_some() {
                format!("{}|{}", r.snils.as_deref().unwrap_or(""), measure)
            } else {
                format!("{}|{}|{}", r.snils.as_deref().unwrap_or(""), r.organization_id.as_deref().unwrap_or(""), measure)
            };
            groups.entry(key).or_default().push(r);
        }
    } else {
        for r in rows {
            groups.insert(r.id.clone(), vec![r]);
        }
    }

    let mut out: Vec<HistRow> = Vec::new();
    let mut seq = 0i64;
    let mut terminations = 0usize;
    let mut messages = Vec::new();
    for (gkey, members) in groups {
        seq += 1;
        let mut base = members[0].clone();
        base.group_key = gkey.clone();
        base.seq = seq;
        base.error_text = None;

        // Earliest decision date: facts/stats may carry different dates.
        let mut dates: Vec<String> = members.iter()
            .filter_map(|m| m.decision_date.clone().filter(|s| !s.trim().is_empty()))
            .collect();
        dates.sort();
        dates.dedup();
        if dates.len() > 1 {
            messages.push(format!("{}: объединены даты решений {}", base.snils.clone().unwrap_or_default(), dates.join(", ")));
        }
        if let Some(d) = dates.first() { base.decision_date = Some(d.clone()); }

        // Merge periods (dedupe identical; extend open dates).
        let mut periods: Vec<Period> = Vec::new();
        let mut period_warn: Option<String> = None;
        for m in &members {
            for p in &m.periods { merge_period(&mut periods, p, &mut period_warn); }
        }
        periods.sort_by(|a, b| a.date_from.cmp(&b.date_from));

        // Detect conflicting reference fields before filling.
        let mut conflicts: Vec<&str> = Vec::new();
        for m in &members {
            for (name, a, b) in [
                ("ОНМСЗ", &base.organization_id, &m.organization_id),
                ("КодМСЗ", &base.kmsz_code, &m.kmsz_code),
                ("форма", &base.form_code, &m.form_code),
                ("ЛМСЗ UUID", &base.local_measure_uuid, &m.local_measure_uuid),
                ("категория UUID", &base.local_category_uuid, &m.local_category_uuid),
            ] {
                if opt(a).is_some() && opt(b).is_some() && a != b && !conflicts.contains(&name) {
                    conflicts.push(name);
                }
            }
            fill_opt(&mut base.organization_id, &m.organization_id);
            fill_opt(&mut base.kmsz_code, &m.kmsz_code);
            fill_opt(&mut base.lmsz_code, &m.lmsz_code);
            fill_opt(&mut base.lmsz_name, &m.lmsz_name);
            fill_opt(&mut base.onmsz_code, &m.onmsz_code);
            fill_opt(&mut base.local_measure_uuid, &m.local_measure_uuid);
            fill_opt(&mut base.local_measure_code, &m.local_measure_code);
            fill_opt(&mut base.local_category_uuid, &m.local_category_uuid);
            fill_opt(&mut base.local_category_code, &m.local_category_code);
            fill_opt(&mut base.form_code, &m.form_code);
            fill_opt(&mut base.periodicity_code, &m.periodicity_code);
            fill_opt(&mut base.financing_code, &m.financing_code);
            fill_opt(&mut base.basis_code, &m.basis_code);
            fill_opt(&mut base.unit_code, &m.unit_code);
            fill_opt(&mut base.last_name, &m.last_name);
            fill_opt(&mut base.first_name, &m.first_name);
            fill_opt(&mut base.middle_name, &m.middle_name);
            fill_opt(&mut base.fio_raw, &m.fio_raw);
            fill_opt(&mut base.birth_date, &m.birth_date);
            fill_opt(&mut base.amount_equiv, &m.amount_equiv);
            if base.related.is_empty() && !m.related.is_empty() { base.related = m.related.clone(); }
        }
        let mut issues: Vec<String> = Vec::new();
        if let Some(w) = period_warn { issues.push(w); }
        if !conflicts.is_empty() { issues.push(format!("не совпадает в группе: {}", conflicts.join(", "))); }
        if !issues.is_empty() { base.error_text = Some(issues.join("; ")); }
        base.periods = periods;
        base.seq = seq;

        if opts.generate_numbers && blank(&base.decision_number) {
            let pat = opts.number_pattern.as_deref().unwrap_or("HIST-{org_code}-{batch}-{seq:6}");
            let code = base.organization_id.as_deref().and_then(|id| org_codes.get(id).cloned()).unwrap_or_else(|| "X".into());
            let batch_short = &batch_id[..8.min(batch_id.len())];
            base.decision_number = Some(format_number(pat, seq, &code, base.decision_date.as_deref().unwrap_or(""), batch_short));
        }
        fill_period_units(&mut base);
        recalc(&mut base);
        out.push(base.clone());

        if opts.include_terminations {
            let max_to = base.periods.iter().filter_map(|p| p.date_to.clone()).max();
            if let Some(to) = max_to {
                if to.as_str() < HIST_END {
                    terminations += 1;
                    let mut t = base.clone();
                    t.id = new_id().to_string();
                    t.group_key = format!("{}|P", base.group_key);
                    t.seq = seq * 1000 + 1;
                    t.doc_type_code = "5".into();
                    t.action_type_code = "3".into();
                    t.periods = Vec::new();
                    t.decision_date = Some(to.clone());
                    t.decision_number = base.decision_number.as_ref().map(|n| format!("{n}-P"));
                    t.extra.clear();
                    t.extra.insert("Решение_СведенияОПриостПрекращ_ДатаПриостПрекращ".into(), to);
                    t.status = "needs_data".into();
                    recalc(&mut t);
                    out.push(t);
                }
            }
        }
    }

    // Replace rows in a transaction.
    let mut conn = db.pool.get()?;
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM hist_rows WHERE batch_id=?1", [batch_id])?;
    let now = now_utc();
    for (i, r) in out.iter_mut().enumerate() {
        r.batch_id = batch_id.to_string();
        r.seq = (i + 1) as i64;
        if r.created_at.is_empty() { r.created_at = now.clone(); }
        r.updated_at = now.clone();
        if r.id.is_empty() { r.id = new_id().to_string(); }
        tx.execute(
            "INSERT INTO hist_rows(id,batch_id,group_key,seq,source,snils,last_name,first_name,middle_name,fio_raw,birth_date,lmsz_code,lmsz_name,local_measure_uuid,local_measure_code,local_category_uuid,local_category_code,kmsz_code,onmsz_code,organization_id,form_code,periodicity_code,financing_code,basis_code,unit_code,decision_number,decision_date,doc_type_code,action_type_code,external_measure_id,periods_json,related_json,extra_json,amount_equiv,source_fact_uuid,source_package_uuid,status,missing_json,error_text,created_at,updated_at,source_file) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36,?37,?38,?39,?40,?41,?42)",
            params![r.id, r.batch_id, r.group_key, r.seq, r.source, r.snils, r.last_name, r.first_name, r.middle_name, r.fio_raw, r.birth_date, r.lmsz_code, r.lmsz_name, r.local_measure_uuid, r.local_measure_code, r.local_category_uuid, r.local_category_code, r.kmsz_code, r.onmsz_code, r.organization_id, r.form_code, r.periodicity_code, r.financing_code, r.basis_code, r.unit_code, r.decision_number, r.decision_date, r.doc_type_code, r.action_type_code, r.external_measure_id, serde_json::to_string(&r.periods)?, serde_json::to_string(&r.related)?, serde_json::to_string(&r.extra)?, r.amount_equiv, r.source_fact_uuid, r.source_package_uuid, r.status, serde_json::to_string(&r.missing)?, r.error_text, r.created_at, r.updated_at, r.source_file],
        )?;
    }
    tx.execute("UPDATE hist_batches SET status='generated' WHERE id=?1", [batch_id])?;
    tx.commit()?;

    let ready = out.iter().filter(|r| r.status == "ready").count();
    let needs = out.len() - ready;
    let with_fio = out.iter().filter(|r| opt(&r.last_name).is_some()).count();
    Ok(HistEnrichSummary {
        batch_id: batch_id.to_string(),
        rows: out.len(),
        filtered,
        with_fio,
        assignments: out.len() - terminations,
        terminations,
        ready,
        needs_data: needs,
        messages,
    })
}

// ============================================================
// Export (isolated from normal decisions/facts)
// ============================================================

fn build_decision(_db: &Db, row: &HistRow, org: &Organization, ext: Option<String>) -> AppResult<(Decision, Citizen)> {
    let snils = row.snils.clone().ok_or_else(|| AppError::validation("нет СНИЛС"))?;
    let org_uuid = uuid::Uuid::parse_str(&org.id)?;
    let number = row.decision_number.clone().ok_or_else(|| AppError::validation("нет номера решения"))?;
    let action = row.action_type_code.clone();
    let dec_uuid = decision_id(org_uuid, &number, &action);
    let citizen = Citizen {
        id: citizen_id(&snils).to_string(),
        snils: snils.clone(),
        last_name: row.last_name.clone().unwrap_or_default(),
        first_name: row.first_name.clone().unwrap_or_default(),
        middle_name: row.middle_name.clone(),
        birth_date: row.birth_date.clone(),
        verification_state: "unverified".into(),
        ..Default::default()
    };
    let external = ext.or_else(|| row.external_measure_id.clone()).or_else(|| {
        if row.doc_type_code == "3" { Some(external_measure_id(dec_uuid)) } else { None }
    });
    let decision = Decision {
        id: dec_uuid.to_string(),
        organization_id: org.id.clone(),
        profile_id: String::new(),
        recipient_id: citizen.id.clone(),
        measure_code: row.kmsz_code.clone().unwrap_or_default(),
        local_measure_uuid: row.local_measure_uuid.clone().unwrap_or_default(),
        local_measure_code: row.local_measure_code.clone().unwrap_or_default(),
        local_category_uuid: row.local_category_uuid.clone().unwrap_or_default(),
        local_category_code: row.local_category_code.clone().unwrap_or_default(),
        region_code: org.region_code.clone(),
        oktmo: org.oktmo.clone(),
        doc_type_code: row.doc_type_code.clone(),
        action_type_code: action,
        decision_number: number,
        decision_date: row.decision_date.clone().unwrap_or_default(),
        tech_datetime: chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string(),
        basis_code: row.basis_code.clone(),
        application_ecp_number: None,
        form_code: row.form_code.clone(),
        periodicity_code: row.periodicity_code.clone(),
        financing_code: row.financing_code.clone(),
        external_measure_id: external,
        ecp_measure_id: None,
        historical: true,
        periods: {
            let mut ps = row.periods.clone();
            if let Some(u) = row.unit_code.clone() {
                for p in ps.iter_mut() {
                    if p.unit_code.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) { p.unit_code = Some(u.clone()); }
                }
            }
            ps
        },
        related: row.related.clone(),
        es_tru: Vec::new(),
        extra: row.extra.clone(),
        workflow_status: "draft".into(),
        ..Default::default()
    };
    Ok((decision, citizen))
}

fn historical_recipient_issues(c: &Citizen, d: &Decision) -> Vec<Issue> {
    let mut out = Vec::new();
    for rp in &d.related {
        if !checks::snils_valid(&rp.snils) {
            out.push(Issue::error("decision", &d.id, "E_HIST_REL_SNILS", "Неверный СНИЛС связанного лица"));
        }
        if rp.birth_date.is_none() && rp.birth_year.is_none() {
            out.push(Issue::error("decision", &d.id, "E_HIST_REL_DOB", "Не заполнена дата рождения связанного лица"));
        }
    }
    if c.last_name.trim().is_empty() || c.first_name.trim().is_empty() {
        out.push(Issue::error("citizen", &c.id, "E_HIST_FIO", "Не заполнено ФИО получателя"));
    }
    if c.birth_date.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
        out.push(Issue::error("citizen", &c.id, "E_HIST_DOB", "Не заполнена дата рождения получателя"));
    }
    if !checks::snils_valid(&c.snils) {
        out.push(Issue::error("citizen", &c.id, "E_SNILS", "Неверный СНИЛС получателя"));
    }
    out
}

struct HistBuilt {
    provider: String,
    decision: Decision,
    citizen: Citizen,
    org: Organization,
}

fn estimate_rows_bytes(rows: &[BTreeMap<String, String>]) -> usize {
    rows.iter().map(|m| m.iter().map(|(k, v)| k.len() + v.len() + 8).sum::<usize>()).sum()
}

pub fn export_batch(db: &Db, batch_id: &str, out_dir: &Path, max_decisions: usize) -> AppResult<HistExportResult> {
    require_central(db)?;
    let _ = get_batch(db, batch_id)?;
    let all = list_rows(db, batch_id, &HistFilter { limit: Some(200000), ..Default::default() })?;
    let ready: Vec<HistRow> = all.iter().filter(|r| r.status == "ready").cloned().collect();
    if ready.is_empty() {
        return Err(AppError::validation("Нет строк со статусом «готова к выгрузке»"));
    }
    let opts = csv_options(db)?;
    let header = decisions_columns();
    let max_decisions = max_decisions.clamp(1, 10000);
    let organizations = super::dictionaries::list_organizations(db)?;
    let org_map: HashMap<String, Organization> = organizations.into_iter().map(|o| (o.id.clone(), o)).collect();

    // Assignment external ids for termination rows.
    let mut ext_map: HashMap<String, String> = HashMap::new();
    for r in &all {
        if r.doc_type_code == "3" {
            if let Some(org) = r.organization_id.as_deref().and_then(|id| org_map.get(id)) {
                if let (Ok(ou), Some(n)) = (uuid::Uuid::parse_str(&org.id), r.decision_number.clone()) {
                    let dec = decision_id(ou, &n, &r.action_type_code);
                    let ext = r.external_measure_id.clone().unwrap_or_else(|| external_measure_id(dec));
                    ext_map.insert(r.group_key.clone(), ext);
                }
            }
        }
    }

    // Build + validate decisions.
    let mut built: Vec<HistBuilt> = Vec::new();
    let mut errors: Vec<(String, Vec<String>)> = Vec::new();
    for r in &ready {
        let org = match r.organization_id.as_deref().and_then(|id| org_map.get(id)) {
            Some(o) => o.clone(),
            None => { errors.push((r.id.clone(), vec!["Не выбран ОНМСЗ".into()])); continue; }
        };
        let ext = if r.doc_type_code == "3" {
            None
        } else {
            let base_key = r.group_key.trim_end_matches("|P").to_string();
            ext_map.get(&base_key).cloned()
        };
        let (d, c) = match build_decision(db, r, &org, ext) {
            Ok(x) => x,
            Err(e) => { errors.push((r.id.clone(), vec![e.message])); continue; }
        };
        let issues = validation::validate_decision(&d, &org);
        let mut msgs: Vec<String> = issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message.clone()).collect();
        msgs.extend(historical_recipient_issues(&c, &d).into_iter().map(|i| i.message));
        if !msgs.is_empty() {
            errors.push((r.id.clone(), msgs));
            continue;
        }
        built.push(HistBuilt { provider: org.provider_id.clone(), decision: d, citizen: c, org });
    }

    if !errors.is_empty() {
        for (id, msgs) in &errors {
            let _ = db.pool.get()?.execute(
                "UPDATE hist_rows SET status='needs_data',error_text=?2,updated_at=?3 WHERE id=?1",
                params![id, msgs.join("; "), now_utc()],
            );
        }
        let details = errors.iter().take(10).map(|(id, m)| format!("{id}: {}", m.join("; "))).collect::<Vec<_>>().join(" | ");
        return Err(AppError::new("E_HIST_VALIDATION", format!("Не готовы к выгрузке: {} строк", errors.len()))
            .with_details(details));
    }

    // Provider must be uniform within a package; split by provider.
    let mut by_provider: BTreeMap<String, Vec<HistBuilt>> = BTreeMap::new();
    for b in built.drain(..) {
        by_provider.entry(b.provider.clone()).or_default().push(b);
    }
    std::fs::create_dir_all(out_dir)?;
    let batch_short = &batch_id[..8.min(batch_id.len())];
    let mut files: Vec<HistExportFile> = Vec::new();
    let mut part_no = 0usize;

    for (provider, decisions) in by_provider {
        let mut chunk: Vec<HistBuilt> = Vec::new();
        let mut chunk_bytes = 0usize;
        for b in decisions {
            let guid = new_guid();
            let item = DecisionExportItem { decision: &b.decision, organization: &b.org, recipient: &b.citizen, record_guid: &guid };
            let maps = build_decision_rows(&item, &opts);
            let est = estimate_rows_bytes(&maps);
            if !chunk.is_empty() && (chunk.len() >= max_decisions || chunk_bytes + est > 18 * 1024 * 1024) {
                flush_hist_chunk(&opts, &header, out_dir, batch_short, &provider, &mut chunk, &mut part_no, &mut files)?;
                chunk_bytes = 0;
            }
            chunk_bytes += est;
            chunk.push(b);
        }
        flush_hist_chunk(&opts, &header, out_dir, batch_short, &provider, &mut chunk, &mut part_no, &mut files)?;
    }
    let total: usize = files.iter().map(|f| f.decision_count).sum();

    let conn = db.pool.get()?;
    conn.execute(
        "INSERT INTO hist_exports(id,batch_id,created_at,files_json,decision_count) VALUES(?1,?2,?3,?4,?5)",
        params![new_id().to_string(), batch_id, now_utc(), serde_json::to_string(&files)?, total as i64],
    )?;
    let now = now_utc();
    for r in &ready {
        conn.execute("UPDATE hist_rows SET status='exported',updated_at=?2 WHERE id=?1", params![r.id, now])?;
    }
    let all_count = all.len();
    let status = if ready.len() == all_count { "exported" } else { "partially_exported" };
    conn.execute("UPDATE hist_batches SET status=?2 WHERE id=?1", params![batch_id, status])?;
    let package_count = files.len();
    Ok(HistExportResult { files, decision_count: total, package_count })
}

#[allow(clippy::too_many_arguments)]
fn flush_hist_chunk(
    opts: &CsvOptions,
    header: &[&str],
    out_dir: &Path,
    batch_short: &str,
    provider: &str,
    chunk: &mut Vec<HistBuilt>,
    part_no: &mut usize,
    files: &mut Vec<HistExportFile>,
) -> AppResult<()> {
    if chunk.is_empty() {
        return Ok(());
    }
    *part_no += 1;
    let package_id = new_guid();
    let count = chunk.len();
    let mut rows = vec![base_row(provider, &package_id, count)];
    for b in chunk.drain(..) {
        let guid = new_guid();
        let item = DecisionExportItem { decision: &b.decision, organization: &b.org, recipient: &b.citizen, record_guid: &guid };
        rows.append(&mut build_decision_rows(&item, opts));
    }
    let fname = format!("hist-{batch_short}-{provider}-part{part_no}.csv");
    let file = write_package(out_dir, &fname, opts.separator, header, &rows)?;
    files.push(HistExportFile { path: file.path, provider_id: provider.to_string(), decision_count: count });
    Ok(())
}

pub fn list_exports(db: &Db, batch_id: &str) -> AppResult<Vec<HistExportRecord>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT id,batch_id,created_at,decision_count,files_json FROM hist_exports WHERE batch_id=?1 ORDER BY created_at DESC")?;
    let rows = stmt.query_map([batch_id], |r| {
        let files_json: String = r.get(4)?;
        Ok(HistExportRecord {
            id: r.get(0)?, batch_id: r.get(1)?, created_at: r.get(2)?, decision_count: r.get(3)?,
            files: serde_json::from_str(&files_json).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}
