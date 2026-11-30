use chrono::{Datelike, NaiveDate};

use rusqlite::{params, Row};

use crate::db::{now_utc, Db};
use crate::domain::models::{Delivery, Fact, FactFilter, FactInput, Provider};
use crate::error::{AppError, AppResult};

use super::common::require_central;
use super::decisions::get_decision;

const COLS: &str = "id,organization_id,decision_id,recipient_id,doc_type_code,fact_status_code,ecp_measure_id,measure_code,amount,unit_code,fact_date,period_from,period_to,delivery_json,provider_json,reason_code,reason_text,revision,annulment_of_id,workflow_status,last_error,created_at,updated_at";

fn map_fact(r: &Row) -> rusqlite::Result<Fact> {
    let dj: String = r.get(13)?;
    let pj: String = r.get(14)?;
    Ok(Fact {
        id: r.get(0)?,
        organization_id: r.get(1)?,
        decision_id: r.get(2)?,
        recipient_id: r.get(3)?,
        doc_type_code: r.get(4)?,
        fact_status_code: r.get(5)?,
        ecp_measure_id: r.get(6)?,
        measure_code: r.get(7)?,
        amount: r.get(8)?,
        unit_code: r.get(9)?,
        fact_date: r.get(10)?,
        period_from: r.get(11)?,
        period_to: r.get(12)?,
        delivery: serde_json::from_str(&dj).unwrap_or_default(),
        provider: serde_json::from_str(&pj).unwrap_or_default(),
        reason_code: r.get(15)?,
        reason_text: r.get(16)?,
        revision: r.get(17)?,
        annulment_of_id: r.get(18)?,
        workflow_status: r.get(19)?,
        last_error: r.get(20)?,
        created_at: r.get(21)?,
        updated_at: r.get(22)?,
    })
}

pub fn get_fact(db: &Db, id: &str) -> AppResult<Fact> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {COLS} FROM facts WHERE id=?1 AND deleted_at IS NULL");
    conn.query_row(&sql, [id], map_fact).map_err(|_| AppError::not_found("факт"))
}

pub fn list_facts(db: &Db, f: &FactFilter) -> AppResult<Vec<Fact>> {
    let conn = db.pool.get()?;
    let mut sql = format!("SELECT {COLS} FROM facts WHERE deleted_at IS NULL");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    let mut n = 0usize;
    if let Some(v) = f.organization_id.as_ref().filter(|s| !s.is_empty()) {
        n += 1; sql.push_str(&format!(" AND organization_id=?{n}")); args.push(Box::new(v.clone()));
    }
    if let Some(v) = f.workflow_status.as_ref().filter(|s| !s.is_empty()) {
        n += 1; sql.push_str(&format!(" AND workflow_status=?{n}")); args.push(Box::new(v.clone()));
    }
    if let Some(m) = f.month.as_ref().filter(|s| !s.is_empty()) {
        let (first, last) = month_bounds(m)?;
        n += 1; sql.push_str(&format!(" AND period_from<=?{n}")); args.push(Box::new(last.format("%Y-%m-%d").to_string()));
        n += 1; sql.push_str(&format!(" AND period_to>=?{n}")); args.push(Box::new(first.format("%Y-%m-%d").to_string()));
    }
    if let Some(v) = f.query.as_ref().filter(|s| !s.is_empty()) {
        n += 1; sql.push_str(&format!(" AND measure_code LIKE ?{n}")); args.push(Box::new(format!("%{}%", v.trim())));
    }
    n += 1; sql.push_str(&format!(" ORDER BY period_from DESC, created_at LIMIT ?{n}")); args.push(Box::new(f.limit.unwrap_or(1000)));
    sql.push_str(&format!(" OFFSET {}", f.offset.unwrap_or(0).max(0)));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter().map(|b| b.as_ref())), map_fact)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

// ---------------------------------------------------------------------------
// Month helpers
// ---------------------------------------------------------------------------

pub fn month_bounds(month: &str) -> AppResult<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::parse_from_str(&format!("{}-01", month.trim()), "%Y-%m-%d")
        .map_err(|_| AppError::validation(format!("Неверный месяц: {month} (ожидается YYYY-MM)")))?;
    let (ny, nm) = if first.month() == 12 { (first.year() + 1, 1) } else { (first.year(), first.month() + 1) };
    let last = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap() - chrono::Duration::days(1);
    Ok((first, last))
}

fn shift_month(d: NaiveDate, delta: i32) -> NaiveDate {
    let total = d.year() * 12 + (d.month() as i32 - 1) + delta;
    let (ny, nm0) = (total / 12, total % 12);
    let nm = (nm0 + 1) as u32;
    let first = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap();
    let (ny2, nm2) = if nm == 12 { (ny + 1, 1) } else { (ny, nm + 1) };
    let last = NaiveDate::from_ymd_opt(ny2, nm2, 1).unwrap() - chrono::Duration::days(1);
    let day = d.day().min(last.day());
    NaiveDate::from_ymd_opt(ny, nm, day).unwrap()
}

// ---------------------------------------------------------------------------
// measure_status: determine whether the measure is active on a date
// ---------------------------------------------------------------------------

pub struct MeasureState {
    pub active: bool,
    pub reason: Option<String>,
}

pub fn measure_status(db: &Db, external_measure_id: &str, as_of: NaiveDate) -> AppResult<MeasureState> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare(
        "SELECT doc_type_code, decision_date, periods_json, extra_json FROM decisions WHERE external_measure_id=?1 AND deleted_at IS NULL AND workflow_status='accepted'",
    )?;
    let rows = stmt.query_map([external_measure_id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
    })?;
    let mut events: Vec<(NaiveDate, bool, String)> = Vec::new();
    let mut has_type3 = false;
    for row in rows {
        let (doc, ddate, pjson, ej) = row?;
        let extra: std::collections::BTreeMap<String, String> = serde_json::from_str(&ej).unwrap_or_default();
        match doc.as_str() {
            "3" => {
                has_type3 = true;
                let periods: Vec<crate::domain::models::Period> = serde_json::from_str(&pjson).unwrap_or_default();
                if let Some(p) = periods.first() {
                    if let Ok(d) = NaiveDate::parse_from_str(&p.date_from, "%Y-%m-%d") {
                        events.push((d, true, "назначение".into()));
                    }
                }
            }
            "5" | "6" => {
                let d = extra.get("Решение_СведенияОПриостПрекращ_ДатаПриостПрекращ").and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                    .or_else(|| NaiveDate::parse_from_str(&ddate, "%Y-%m-%d").ok());
                if let Some(d) = d { events.push((d, false, if doc == "5" { "приостановлено" } else { "прекращено" }.into())); }
            }
            "7" => {
                if let Ok(d) = NaiveDate::parse_from_str(&ddate, "%Y-%m-%d") { events.push((d, false, "аннулировано".into())); }
            }
            "8" | "9" => {
                let d = extra.get("Решение_СведенияОВозобновлении_ДатаВозобновления").and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                if let Some(d) = d { events.push((d, true, "возобновлено".into())); }
            }
            "12" => {
                let d = extra.get("Решение_СведенияОПродлении_ДатаПо").and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
                    .or_else(|| NaiveDate::parse_from_str(&ddate, "%Y-%m-%d").ok());
                if let Some(d) = d { events.push((d, true, "продлено".into())); }
            }
            _ => {}
        }
    }
    events.sort_by_key(|e| e.0);
    let state = events.iter().filter(|e| e.0 <= as_of).last();
    match state {
        Some((_, active, reason)) => Ok(MeasureState { active: *active, reason: Some(reason.clone()) }),
        None => Ok(MeasureState { active: has_type3, reason: None }),
    }
}

// ---------------------------------------------------------------------------
// CRUD
// ---------------------------------------------------------------------------

pub fn upsert_fact(db: &Db, input: &FactInput) -> AppResult<Fact> {
    require_central(db)?;
    let decision = get_decision(db, &input.decision_id)?;
    if decision.doc_type_code != "3" {
        return Err(AppError::validation("Факт можно создать только на решение типа 3 (назначение)"));
    }
    let ecp = decision.ecp_measure_id.clone().unwrap_or_default();
    if ecp.is_empty() {
        return Err(AppError::new("E_FACT_ECP_ID", "У решения не заполнен ИД меры ЕЦП — сначала загрузите решение и импортируйте протокол"));
    }
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;
    let delivery_json = serde_json::to_string(&input.delivery.clone().unwrap_or_default())?;
    let provider_json = serde_json::to_string(&input.provider.clone().unwrap_or_default())?;
    match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let existing = get_fact(db, id)?;
            if matches!(existing.workflow_status.as_str(), "accepted" | "annulled" | "exported") {
                return Err(AppError::conflict("Факт выгружен/принят — исправление через тип 16"));
            }
            conn.execute(
                "UPDATE facts SET fact_status_code=?2,amount=?3,unit_code=?4,fact_date=?5,period_from=?6,period_to=?7,delivery_json=?8,provider_json=?9,reason_code=?10,reason_text=?11,workflow_status='draft',updated_at=?12,origin_node=?13,rev=rev+1 WHERE id=?1",
                params![id, input.fact_status_code, input.amount, input.unit_code, input.fact_date, input.period_from, input.period_to, delivery_json, provider_json, input.reason_code, input.reason_text, now, node],
            )?;
            get_fact(db, id)
        }
        _ => {
            let id = uuid::Uuid::now_v7().to_string();
            conn.execute(
                "INSERT INTO facts(id,organization_id,decision_id,recipient_id,doc_type_code,fact_status_code,ecp_measure_id,measure_code,amount,unit_code,fact_date,period_from,period_to,delivery_json,provider_json,reason_code,reason_text,revision,workflow_status,created_at,updated_at,origin_node,rev) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,1,'draft',?18,?18,?19,1)",
                params![id, decision.organization_id, decision.id, decision.recipient_id, input.doc_type_code, input.fact_status_code, ecp, decision.measure_code, input.amount, input.unit_code, input.fact_date, input.period_from, input.period_to, delivery_json, provider_json, input.reason_code, input.reason_text, now, node],
            )?;
            get_fact(db, &id)
        }
    }
}

pub fn delete_fact(db: &Db, id: &str) -> AppResult<()> {
    require_central(db)?;
    let conn = db.pool.get()?;
    let status: String = conn.query_row("SELECT workflow_status FROM facts WHERE id=?1 AND deleted_at IS NULL", [id], |r| r.get(0))
        .map_err(|_| AppError::not_found("факт"))?;
    if status != "draft" {
        return Err(AppError::conflict("Удалять можно только черновики фактов"));
    }
    conn.execute("UPDATE facts SET deleted_at=?2,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?])?;
    Ok(())
}

pub fn set_fact_status(db: &Db, id: &str, status: &str) -> AppResult<()> {
    let conn = db.pool.get()?;
    conn.execute("UPDATE facts SET workflow_status=?2,updated_at=?3,origin_node=?4,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
        params![id, status, now_utc(), db.node_id()?])?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Generation / duplication / monthly cycle
// ---------------------------------------------------------------------------

#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactGenSummary {
    pub created: usize,
    pub skipped: usize,
    pub messages: Vec<String>,
}

fn fact_date_for(rule: &str, month: &str) -> AppResult<String> {
    let (first, last) = month_bounds(month)?;
    Ok(match rule {
        "first_day" => first.format("%Y-%m-%d").to_string(),
        _ => last.format("%Y-%m-%d").to_string(),
    })
}

fn fact_exists(conn: &rusqlite::Connection, decision_id: &str, from: &str, to: &str, doc: &str, revision: i64) -> rusqlite::Result<bool> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM facts WHERE decision_id=?1 AND period_from=?2 AND period_to=?3 AND doc_type_code=?4 AND revision=?5 AND deleted_at IS NULL",
        params![decision_id, from, to, doc, revision], |r| r.get(0))?;
    Ok(n > 0)
}

/// Create draft type-15 facts for accepted type-3 decisions active in `month`.
pub fn generate_from_decisions(db: &Db, org_id: &str, profile_id: Option<&str>, month: &str) -> AppResult<FactGenSummary> {
    require_central(db)?;
    let (first, last) = month_bounds(month)?;
    let conn = db.pool.get()?;
    let mut sql = String::from("SELECT id, profile_id, recipient_id, measure_code, external_measure_id, periods_json FROM decisions WHERE deleted_at IS NULL AND workflow_status='accepted' AND doc_type_code='3' AND organization_id=?1");
    if profile_id.is_some() {
        sql.push_str(" AND profile_id=?2");
    }
    let mut stmt = conn.prepare(&sql)?;
    let mut rows: Vec<(String, String, String, String, Option<String>, String)> = Vec::new();
    {
        let mapper = |r: &Row| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?));
        let it = if let Some(pid) = profile_id {
            stmt.query_map(params![org_id, pid], mapper)?
        } else {
            stmt.query_map(params![org_id], mapper)?
        };
        for row in it { rows.push(row?); }
    }
    drop(stmt);

    let mut summary = FactGenSummary::default();
    for (decision_id, prof_id, recipient_id, measure_code, ext, pjson) in rows {
        let ext = match ext { Some(e) if !e.trim().is_empty() => e, _ => { summary.skipped += 1; summary.messages.push(format!("Решение {decision_id}: нет ИД меры ЕЦП")); continue; } };
        let periods: Vec<crate::domain::models::Period> = serde_json::from_str(&pjson).unwrap_or_default();
        let covering = periods.iter().find(|p| {
            let pf = NaiveDate::parse_from_str(&p.date_from, "%Y-%m-%d").ok();
            let pt = p.date_to.as_ref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
            match (pf, pt) {
                (Some(a), Some(b)) => a <= last && b >= first,
                (Some(a), None) => a <= last,
                _ => false,
            }
        });
        let period = match covering { Some(p) => p, None => { summary.skipped += 1; continue; } };
        let state = measure_status(db, &ext, last)?;
        if !state.active { summary.skipped += 1; summary.messages.push(format!("Решение {decision_id}: мера неактивна на конец месяца ({})", state.reason.unwrap_or_default())); continue; }
        let (pf, _pl) = month_bounds(month)?;
        let from = pf.format("%Y-%m-%d").to_string();
        let to = last.format("%Y-%m-%d").to_string();
        if fact_exists(&conn, &decision_id, &from, &to, "15", 1)? { summary.skipped += 1; continue; }
        let prof = match super::dictionaries::get_profile(db, &prof_id) { Ok(p) => p, Err(_) => { summary.skipped += 1; continue; } };
        let fdate = fact_date_for(&prof.fact_date_rule, month)?;
        let delivery: Delivery = serde_json::from_str(&prof.default_delivery_json).unwrap_or_default();
        let provider: Provider = serde_json::from_str(&prof.default_provider_json).unwrap_or_default();
        let fact = FactInput {
            id: None,
            organization_id: org_id.to_string(),
            decision_id: decision_id.clone(),
            doc_type_code: "15".into(),
            fact_status_code: prof.default_status_fact_code.clone(),
            amount: period.amount.clone().or(Some(prof.default_amount.clone())),
            unit_code: period.unit_code.clone().or(Some(prof.unit_code.clone())),
            fact_date: Some(fdate),
            period_from: from,
            period_to: to,
            delivery: Some(delivery),
            provider: Some(provider),
            reason_code: None,
            reason_text: None,
        };
        match upsert_fact(db, &fact) {
            Ok(_) => summary.created += 1,
            Err(e) => { summary.skipped += 1; summary.messages.push(format!("Решение {decision_id}: {e}")); }
        }
    }
    Ok(summary)
}

/// Duplicate accepted facts from `source_month` into `target_month`.
pub fn duplicate_month(db: &Db, source_month: &str, target_month: &str, org_id: Option<&str>, profile_id: Option<&str>, include_exported: bool) -> AppResult<FactGenSummary> {
    require_central(db)?;
    let (sfirst, slast) = month_bounds(source_month)?;
    let (tfirst, tlast) = month_bounds(target_month)?;
    let conn = db.pool.get()?;
    let statuses = if include_exported { "('accepted','exported')" } else { "('accepted')" };
    let mut sql = format!(
        "SELECT id FROM facts WHERE deleted_at IS NULL AND workflow_status IN {statuses} AND period_from<=?1 AND period_to>=?2"
    );
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![
        Box::new(slast.format("%Y-%m-%d").to_string()),
        Box::new(sfirst.format("%Y-%m-%d").to_string()),
    ];
    let mut n = 2;
    if let Some(o) = org_id.filter(|s| !s.is_empty()) { n += 1; sql.push_str(&format!(" AND organization_id=?{n}")); args.push(Box::new(o.to_string())); }
    if let Some(p) = profile_id.filter(|s| !s.is_empty()) { n += 1; sql.push_str(&format!(" AND EXISTS (SELECT 1 FROM decisions dd WHERE dd.id=facts.decision_id AND dd.profile_id=?{n})")); args.push(Box::new(p.to_string())); }
    let mut stmt = conn.prepare(&sql)?;
    let ids: Vec<String> = stmt.query_map(rusqlite::params_from_iter(args.iter().map(|b| b.as_ref())), |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?;
    drop(stmt);

    let mut summary = FactGenSummary::default();
    for id in ids {
        let f = match get_fact(db, &id) { Ok(f) => f, Err(_) => continue };
        let d = match get_decision(db, &f.decision_id) { Ok(d) => d, Err(_) => { summary.skipped += 1; continue; } };
        if d.doc_type_code != "3" { summary.skipped += 1; summary.messages.push(format!("Факт {id}: решение не типа 3")); continue; }
        let ext = d.ecp_measure_id.clone().unwrap_or_default();
        if ext.is_empty() { summary.skipped += 1; summary.messages.push(format!("Факт {id}: у решения нет ИД меры ЕЦП")); continue; }
        let state = measure_status(db, d.external_measure_id.as_deref().unwrap_or(""), tlast)?;
        if !state.active { summary.skipped += 1; summary.messages.push(format!("Факт {id}: мера неактивна в целевом месяце")); continue; }
        // Compute target period.
        let src_full_month = f.period_from == sfirst.format("%Y-%m-%d").to_string()
            && f.period_to == slast.format("%Y-%m-%d").to_string();
        let (nf, nt) = if src_full_month {
            (tfirst.format("%Y-%m-%d").to_string(), tlast.format("%Y-%m-%d").to_string())
        } else {
            let pf = NaiveDate::parse_from_str(&f.period_from, "%Y-%m-%d").unwrap();
            let pt = NaiveDate::parse_from_str(&f.period_to, "%Y-%m-%d").unwrap();
            (shift_month(pf, 1).format("%Y-%m-%d").to_string(), shift_month(pt, 1).format("%Y-%m-%d").to_string())
        };
        if fact_exists(&conn, &f.decision_id, &nf, &nt, "15", 1)? { summary.skipped += 1; continue; }
        let nfdate = f.fact_date.as_ref().and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()).map(|d| shift_month(d, 1).format("%Y-%m-%d").to_string());
        let input = FactInput {
            id: None,
            organization_id: f.organization_id.clone(),
            decision_id: f.decision_id.clone(),
            doc_type_code: "15".into(),
            fact_status_code: f.fact_status_code.clone(),
            amount: f.amount.clone(),
            unit_code: f.unit_code.clone(),
            fact_date: nfdate.or(f.fact_date.clone()),
            period_from: nf,
            period_to: nt,
            delivery: Some(f.delivery.clone()),
            provider: Some(f.provider.clone()),
            reason_code: f.reason_code.clone(),
            reason_text: f.reason_text.clone(),
        };
        match upsert_fact(db, &input) {
            Ok(_) => summary.created += 1,
            Err(e) => { summary.skipped += 1; summary.messages.push(format!("Факт {id}: {e}")); }
        }
    }
    Ok(summary)
}

/// Add facts for decisions active in `target_month` that are missing from
/// `source_month` (i.e. new decisions since). Delegates to generation.
pub fn add_missing(db: &Db, target_month: &str, org_id: &str, profile_id: Option<&str>) -> AppResult<FactGenSummary> {
    generate_from_decisions(db, org_id, profile_id, target_month)
}

/// Create a type-16 annulment draft for an accepted fact.
pub fn create_annulment(db: &Db, fact_id: &str) -> AppResult<Fact> {
    require_central(db)?;
    let orig = get_fact(db, fact_id)?;
    let conn = db.pool.get()?;
    let id = uuid::Uuid::now_v7().to_string();
    let now = now_utc();
    let node = db.node_id()?;
    conn.execute(
        "INSERT INTO facts(id,organization_id,decision_id,recipient_id,doc_type_code,ecp_measure_id,measure_code,period_from,period_to,revision,annulment_of_id,workflow_status,created_at,updated_at,origin_node,rev) VALUES(?1,?2,?3,?4,'16',?5,?6,?7,?8,1,?9,'draft',?10,?10,?11,1)",
        params![id, orig.organization_id, orig.decision_id, orig.recipient_id, orig.ecp_measure_id, orig.measure_code, orig.period_from, orig.period_to, fact_id, now, node],
    )?;
    get_fact(db, &id)
}
