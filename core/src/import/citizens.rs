use std::path::Path;

use serde::Serialize;

use crate::db::Db;
use crate::domain::checks;
use crate::domain::models::CitizenInput;
use crate::error::AppResult;
use crate::service::citizens::{find_by_snils, upsert_citizen};

use super::excel::{norm_header, parse_date_str, read_table_strings};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
    SkipExisting,
    FillEmpty,
    UpdateAll,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    pub row: usize,
    pub snils: Option<String>,
    pub last_name: Option<String>,
    pub first_name: Option<String>,
    pub group_label: Option<String>,
    pub status: String, // valid | invalid | duplicate_in_file | duplicate_in_db
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub rows: Vec<PreviewRow>,
    pub valid: usize,
    pub invalid: usize,
    pub duplicates: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: usize,
    pub updated: usize,
    pub skipped: usize,
    pub errors: Vec<PreviewRow>,
}

struct Cols {
    snils: Option<usize>,
    last: Option<usize>,
    first: Option<usize>,
    middle: Option<usize>,
    birth: Option<usize>,
    group: Option<usize>,
}

fn find(headers: &[String], aliases: &[&str]) -> Option<usize> {
    headers.iter().position(|h| {
        let nh = norm_header(h);
        aliases.iter().any(|a| nh.contains(a))
    })
}

fn detect(headers: &[String]) -> Cols {
    Cols {
        snils: find(headers, &["снилс", "snils", "страховойномер"]),
        last: find(headers, &["фамилия", "surname", "lastname"]),
        first: find(headers, &["имя", "firstname"]),
        middle: find(headers, &["отчество", "middlename", "patronymic"]),
        birth: find(headers, &["датарождения", "др", "birth"]),
        group: find(headers, &["класс", "группа", "школа", "group"]),
    }
}

fn cell(row: &[String], idx: Option<usize>) -> Option<String> {
    idx.and_then(|i| row.get(i)).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Parse a citizen row into (snils, last, first, middle, birth, group).
fn parse_row(row: &[String], c: &Cols) -> (Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>) {
    let snils = cell(row, c.snils).map(|s| s.chars().filter(|ch| ch.is_ascii_digit()).collect::<String>());
    let last = cell(row, c.last);
    let first = cell(row, c.first);
    let middle = cell(row, c.middle);
    let birth = cell(row, c.birth).and_then(|s| parse_date_str(&s).or(Some(s)));
    let group = cell(row, c.group);
    (snils, last, first, middle, birth, group)
}

pub fn preview(db: &Db, path: &Path) -> AppResult<ImportPreview> {
    let table = read_table_strings(path)?;
    if table.is_empty() {
        return Ok(ImportPreview::default());
    }
    let cols = detect(&table[0]);
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out = ImportPreview::default();
    for (i, row) in table.iter().enumerate().skip(1) {
        let (snils, last, first, middle, birth, group) = parse_row(row, &cols);
        let snils = match snils { Some(s) if !s.is_empty() => s, _ => { continue; } };
        let (status, message) = if !checks::snils_valid(&snils) {
            out.invalid += 1;
            ("invalid".to_string(), "Неверный СНИЛС".to_string())
        } else if !seen.insert(snils.clone()) {
            out.duplicates += 1;
            ("duplicate_in_file".to_string(), "Дубль в файле".to_string())
        } else if find_by_snils(db, &snils)?.is_some() {
            out.duplicates += 1;
            ("duplicate_in_db".to_string(), "Уже есть в базе".to_string())
        } else {
            out.valid += 1;
            ("valid".to_string(), String::new())
        };
        let _ = (last, first, middle, birth, group);
        out.rows.push(PreviewRow { row: i + 1, snils: Some(snils), last_name: cell(row, cols.last), first_name: cell(row, cols.first), group_label: cell(row, cols.group), status, message });
    }
    Ok(out)
}

pub fn apply(db: &Db, path: &Path, mode: UpdateMode) -> AppResult<ImportResult> {
    let table = read_table_strings(path)?;
    let mut result = ImportResult::default();
    if table.is_empty() {
        return Ok(result);
    }
    let cols = detect(&table[0]);
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (i, row) in table.iter().enumerate().skip(1) {
        let (snils, last, first, middle, birth, group) = parse_row(row, &cols);
        let snils = match snils { Some(s) if !s.is_empty() => s, _ => continue };
        if !checks::snils_valid(&snils) {
            result.errors.push(PreviewRow { row: i + 1, snils: Some(snils), last_name: last, first_name: first, group_label: group, status: "invalid".into(), message: "Неверный СНИЛС".into() });
            continue;
        }
        if !seen.insert(snils.clone()) {
            result.skipped += 1;
            continue;
        }
        if last.is_none() || first.is_none() {
            result.errors.push(PreviewRow { row: i + 1, snils: Some(snils), last_name: last, first_name: first, group_label: group, status: "invalid".into(), message: "Не заполнены фамилия/имя".into() });
            continue;
        }
        let existing = find_by_snils(db, &snils)?;
        match existing {
            Some(c) => match mode {
                UpdateMode::SkipExisting => result.skipped += 1,
                UpdateMode::FillEmpty => {
                    let input = CitizenInput {
                        id: Some(c.id.clone()),
                        snils: c.snils.clone(),
                        last_name: if c.last_name.is_empty() { last.unwrap_or_default() } else { c.last_name.clone() },
                        first_name: if c.first_name.is_empty() { first.unwrap_or_default() } else { c.first_name.clone() },
                        middle_name: c.middle_name.clone().or(middle),
                        birth_date: c.birth_date.clone().or(birth),
                        birth_day: c.birth_day,
                        birth_month: c.birth_month,
                        birth_year: c.birth_year,
                        group_label: c.group_label.clone().or(group),
                        notes: c.notes.clone(),
                    };
                    upsert_citizen(db, input)?;
                    result.updated += 1;
                }
                UpdateMode::UpdateAll => {
                    let input = CitizenInput {
                        id: Some(c.id.clone()),
                        snils: c.snils.clone(),
                        last_name: last.unwrap_or(c.last_name.clone()),
                        first_name: first.unwrap_or(c.first_name.clone()),
                        middle_name: middle.or(c.middle_name.clone()),
                        birth_date: birth.or(c.birth_date.clone()),
                        birth_day: c.birth_day,
                        birth_month: c.birth_month,
                        birth_year: c.birth_year,
                        group_label: group.or(c.group_label.clone()),
                        notes: c.notes.clone(),
                    };
                    upsert_citizen(db, input)?;
                    result.updated += 1;
                }
            },
            None => {
                let bd = birth.clone();
                let (bday, bmonth, byear) = match &bd {
                    Some(_) => (None, None, None),
                    None => (None, None, Some(1900)),
                };
                upsert_citizen(db, CitizenInput {
                    id: None,
                    snils,
                    last_name: last.unwrap_or_default(),
                    first_name: first.unwrap_or_default(),
                    middle_name: middle,
                    birth_date: bd,
                    birth_day: bday,
                    birth_month: bmonth,
                    birth_year: byear,
                    group_label: group,
                    notes: None,
                })?;
                result.imported += 1;
            }
        }
    }
    Ok(result)
}
