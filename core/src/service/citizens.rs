use rusqlite::{params, Row};

use crate::db::{now_utc, Db};
use crate::domain::checks;
use crate::domain::ids::citizen_id;
use crate::domain::models::{Citizen, CitizenFilter, CitizenInput};
use crate::error::{AppError, AppResult};

use super::common::{normalize_opt, require_central};

const COLS: &str = "id,snils,last_name,first_name,middle_name,birth_date,birth_day,birth_month,birth_year,verification_state,verification_error,verified_at,group_label,notes,created_at,updated_at";

fn map_citizen(r: &Row) -> rusqlite::Result<Citizen> {
    Ok(Citizen {
        id: r.get(0)?,
        snils: r.get(1)?,
        last_name: r.get(2)?,
        first_name: r.get(3)?,
        middle_name: r.get(4)?,
        birth_date: r.get(5)?,
        birth_day: r.get(6)?,
        birth_month: r.get(7)?,
        birth_year: r.get(8)?,
        verification_state: r.get(9)?,
        verification_error: r.get(10)?,
        verified_at: r.get(11)?,
        group_label: r.get(12)?,
        notes: r.get(13)?,
        created_at: r.get(14)?,
        updated_at: r.get(15)?,
    })
}

pub fn get_citizen(db: &Db, id: &str) -> AppResult<Citizen> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {COLS} FROM citizens WHERE id=?1 AND deleted_at IS NULL");
    conn.query_row(&sql, [id], map_citizen).map_err(|_| AppError::not_found("гражданин"))
}

pub fn find_by_snils(db: &Db, snils: &str) -> AppResult<Option<Citizen>> {
    let conn = db.pool.get()?;
    let digits: String = snils.chars().filter(|c| c.is_ascii_digit()).collect();
    let sql = format!("SELECT {COLS} FROM citizens WHERE snils=?1 AND deleted_at IS NULL");
    match conn.query_row(&sql, [digits], map_citizen) {
        Ok(c) => Ok(Some(c)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn list_citizens(db: &Db, f: &CitizenFilter) -> AppResult<Vec<Citizen>> {
    let conn = db.pool.get()?;
    let mut sql = format!("SELECT {COLS} FROM citizens WHERE deleted_at IS NULL");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(q) = f.query.as_ref().filter(|q| !q.trim().is_empty()) {
        sql.push_str(" AND (last_name LIKE ?1 OR first_name LIKE ?1 OR middle_name LIKE ?1 OR snils LIKE ?1)");
        args.push(Box::new(format!("%{}%", q.trim())));
    }
    let mut idx = args.len();
    if let Some(g) = f.group_label.as_ref().filter(|q| !q.trim().is_empty()) {
        idx += 1;
        sql.push_str(&format!(" AND group_label = ?{idx}"));
        args.push(Box::new(g.clone()));
    }
    if let Some(v) = f.verification_state.as_ref().filter(|q| !q.trim().is_empty()) {
        idx += 1;
        sql.push_str(&format!(" AND verification_state = ?{idx}"));
        args.push(Box::new(v.clone()));
    }
    sql.push_str(" ORDER BY last_name, first_name LIMIT ?");
    let limit = f.limit.unwrap_or(500);
    sql.push_str(&(args.len() + 1).to_string());
    args.push(Box::new(limit));
    let offset = f.offset.unwrap_or(0);
    sql.push_str(&format!(" OFFSET {}", offset.max(0)));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter().map(|b| b.as_ref())), map_citizen)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn count_citizens(db: &Db) -> AppResult<i64> {
    let conn = db.pool.get()?;
    Ok(conn.query_row("SELECT count(*) FROM citizens WHERE deleted_at IS NULL", [], |r| r.get(0))?)
}

/// Validate citizen fields. Errors block save; returns Vec of Russian messages.
fn check_fields(input: &CitizenInput) -> AppResult<()> {
    checks::require_snils(&input.snils)?;
    if checks::norm_name(&input.last_name).is_empty() {
        return Err(AppError::new("E_DEC_REQ", "Не заполнена фамилия"));
    }
    if checks::norm_name(&input.first_name).is_empty() {
        return Err(AppError::new("E_DEC_REQ", "Не заполнено имя"));
    }
    let has_full = input.birth_date.as_ref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    let has_special = input.birth_year.is_some();
    if has_full && has_special {
        return Err(AppError::validation("Укажите либо полную дату рождения, либо особую (день/месяц/год), не обе"));
    }
    if !has_full && !has_special {
        return Err(AppError::validation("Укажите дату рождения (полную или особую)"));
    }
    if has_full {
        let d = checks::parse_date(input.birth_date.as_ref().unwrap())?;
        if d > chrono::Local::now().date_naive() {
            return Err(AppError::new("E_DATE", "Дата рождения в будущем"));
        }
        let age = chrono::Local::now().date_naive().signed_duration_since(d).num_days() / 365;
        if !(0..=120).contains(&age) {
            return Err(AppError::new("E_DATE", "Возраст вне диапазона 0–120 лет"));
        }
    } else {
        if let Some(m) = input.birth_month {
            if !(1..=12).contains(&m) {
                return Err(AppError::validation("Месяц рождения должен быть 1–12"));
            }
        }
        if let Some(dd) = input.birth_day {
            if !(1..=31).contains(&dd) {
                return Err(AppError::validation("День рождения должен быть 1–31"));
            }
        }
    }
    Ok(())
}

pub fn upsert_citizen(db: &Db, input: CitizenInput) -> AppResult<Citizen> {
    check_fields(&input)?;
    let digits: String = input.snils.chars().filter(|c| c.is_ascii_digit()).collect();
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;

    let birth_date = normalize_opt(&input.birth_date);
    let (bd, bday, bmonth, byear) = if birth_date.is_some() {
        (birth_date, None, None, None)
    } else {
        (None, input.birth_day, input.birth_month, input.birth_year)
    };

    match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let existing = get_citizen(db, id)?;
            if existing.snils != digits {
                return Err(AppError::new(
                    "E_CONFLICT",
                    "СНИЛС нельзя изменить обычным редактированием — используйте «Перевыпустить СНИЛС»",
                ));
            }
            // If names/birth changed after acceptance, reset verification.
            let changed = existing.last_name != checks::norm_name(&input.last_name)
                || existing.first_name != checks::norm_name(&input.first_name)
                || existing.birth_date != bd
                || existing.birth_year != byear;
            let (vstate, verr, vat): (String, Option<String>, Option<String>) = if changed {
                ("unverified".into(), None, None)
            } else {
                (existing.verification_state, existing.verification_error, existing.verified_at)
            };
            conn.execute(
                "UPDATE citizens SET last_name=?2,first_name=?3,middle_name=?4,birth_date=?5,birth_day=?6,birth_month=?7,birth_year=?8,group_label=?9,notes=?10,verification_state=?11,verification_error=?12,verified_at=?13,updated_at=?14,origin_node=?15,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
                params![id, checks::norm_name(&input.last_name), checks::norm_name(&input.first_name), normalize_opt(&input.middle_name), bd, bday, bmonth, byear, normalize_opt(&input.group_label), normalize_opt(&input.notes), vstate, verr, vat, now, node],
            )?;
            get_citizen(db, id)
        }
        _ => {
            let id = citizen_id(&digits).to_string();
            // Deterministic id: if a (soft-deleted) row exists, revive it.
            conn.execute(
                "INSERT INTO citizens(id,snils,last_name,first_name,middle_name,birth_date,birth_day,birth_month,birth_year,verification_state,group_label,notes,created_at,updated_at,origin_node,rev,deleted_at)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'unverified',?10,?11,?12,?12,?13,1,NULL)
                 ON CONFLICT(id) DO UPDATE SET snils=excluded.snils,last_name=excluded.last_name,first_name=excluded.first_name,middle_name=excluded.middle_name,birth_date=excluded.birth_date,birth_day=excluded.birth_day,birth_month=excluded.birth_month,birth_year=excluded.birth_year,group_label=excluded.group_label,notes=excluded.notes,deleted_at=NULL,updated_at=excluded.updated_at,origin_node=excluded.origin_node,rev=citizens.rev+1",
                params![id, digits, checks::norm_name(&input.last_name), checks::norm_name(&input.first_name), normalize_opt(&input.middle_name), bd, bday, bmonth, byear, normalize_opt(&input.group_label), normalize_opt(&input.notes), now, node],
            )?;
            get_citizen(db, &id)
        }
    }
}

pub fn delete_citizen(db: &Db, id: &str) -> AppResult<()> {
    let conn = db.pool.get()?;
    let used: i64 = conn.query_row(
        "SELECT (SELECT count(*) FROM decisions WHERE recipient_id=?1 AND deleted_at IS NULL) + (SELECT count(*) FROM facts WHERE recipient_id=?1 AND deleted_at IS NULL)",
        [id], |r| r.get(0))?;
    if used > 0 {
        return Err(AppError::conflict("Нельзя удалить гражданина: есть связанные решения или факты"));
    }
    conn.execute("UPDATE citizens SET deleted_at=?2,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?])?;
    Ok(())
}

/// Re-issue SNILS: only allowed when the citizen has no exported/accepted
/// decisions or facts. Creates a new citizen (new UUIDv5), repoints references,
/// and soft-deletes the old one, in one transaction.
pub fn reissue_snils(db: &Db, old_id: &str, new_snils: &str) -> AppResult<Citizen> {
    require_central(db)?;
    checks::require_snils(new_snils)?;
    let digits: String = new_snils.chars().filter(|c| c.is_ascii_digit()).collect();
    let old = get_citizen(db, old_id)?;
    if old.snils == digits {
        return Err(AppError::validation("Новый СНИЛС совпадает со старым"));
    }
    let mut conn = db.pool.get()?;
    let blocked: i64 = conn.query_row(
        "SELECT (SELECT count(*) FROM decisions WHERE recipient_id=?1 AND deleted_at IS NULL AND workflow_status IN ('exported','accepted'))
              + (SELECT count(*) FROM facts WHERE recipient_id=?1 AND deleted_at IS NULL AND workflow_status IN ('exported','accepted'))",
        [old_id], |r| r.get(0))?;
    if blocked > 0 {
        return Err(AppError::conflict(
            "Нельзя перевыпустить СНИЛС: есть выгруженные/принятые решения или факты. Создайте корректирующее решение.",
        ));
    }
    let new_id = citizen_id(&digits).to_string();
    let now = now_utc();
    let node = db.node_id()?;
    let tx = conn.transaction()?;
    // Copy the old citizen into a new row with the new SNILS and deterministic id.
    tx.execute(
        "INSERT INTO citizens(id,snils,last_name,first_name,middle_name,birth_date,birth_day,birth_month,birth_year,verification_state,group_label,notes,created_at,updated_at,origin_node,rev)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,'unverified',?10,?11,?12,?12,?13,1)",
        params![new_id, digits, old.last_name, old.first_name, old.middle_name, old.birth_date, old.birth_day, old.birth_month, old.birth_year, old.group_label, old.notes, now, node],
    )?;
    tx.execute("UPDATE decisions SET recipient_id=?2, updated_at=?3, origin_node=?4, rev=rev+1 WHERE recipient_id=?1", params![old_id, new_id, now, node])?;
    tx.execute("UPDATE facts SET recipient_id=?2, updated_at=?3, origin_node=?4, rev=rev+1 WHERE recipient_id=?1", params![old_id, new_id, now, node])?;
    tx.execute("UPDATE citizens SET deleted_at=?2, updated_at=?2, origin_node=?3, rev=rev+1 WHERE id=?1", params![old_id, now, node])?;
    tx.commit()?;
    get_citizen(db, &new_id)
}
