use std::collections::BTreeMap;

use rusqlite::{params, Row};

use crate::db::{now_utc, Db};
use crate::domain::ids::{decision_id, external_measure_id};
use crate::domain::models::{
    Decision, DecisionFilter, DecisionInput, EsTru, Period, RelatedPerson,
};
use crate::domain::validation::{is_reference_type, validate_decision};
use crate::error::{AppError, AppResult};

use super::dictionaries::{get_measure, get_organization, get_profile};
use super::citizens::get_citizen;

const COLS: &str = "id,organization_id,profile_id,recipient_id,measure_code,local_measure_uuid,local_measure_code,local_category_uuid,local_category_code,region_code,oktmo,doc_type_code,action_type_code,decision_number,decision_date,tech_datetime,basis_code,application_ecp_number,form_code,periodicity_code,financing_code,external_measure_id,ecp_measure_id,historical,periods_json,related_json,es_tru_json,extra_json,workflow_status,last_error,created_at,updated_at";

fn parse_or_default<T: serde::de::DeserializeOwned + Default>(s: &str) -> T {
    serde_json::from_str(s).unwrap_or_default()
}

fn map_decision(r: &Row) -> rusqlite::Result<Decision> {
    let periods_json: String = r.get(24)?;
    let related_json: String = r.get(25)?;
    let es_tru_json: String = r.get(26)?;
    let extra_json: String = r.get(27)?;
    Ok(Decision {
        id: r.get(0)?,
        organization_id: r.get(1)?,
        profile_id: r.get(2)?,
        recipient_id: r.get(3)?,
        measure_code: r.get(4)?,
        local_measure_uuid: r.get(5)?,
        local_measure_code: r.get(6)?,
        local_category_uuid: r.get(7)?,
        local_category_code: r.get(8)?,
        region_code: r.get(9)?,
        oktmo: r.get(10)?,
        doc_type_code: r.get(11)?,
        action_type_code: r.get(12)?,
        decision_number: r.get(13)?,
        decision_date: r.get(14)?,
        tech_datetime: r.get(15)?,
        basis_code: r.get(16)?,
        application_ecp_number: r.get(17)?,
        form_code: r.get(18)?,
        periodicity_code: r.get(19)?,
        financing_code: r.get(20)?,
        external_measure_id: r.get(21)?,
        ecp_measure_id: r.get(22)?,
        historical: r.get::<_, i64>(23)? != 0,
        periods: parse_or_default::<Vec<Period>>(&periods_json),
        related: parse_or_default::<Vec<RelatedPerson>>(&related_json),
        es_tru: parse_or_default::<Vec<EsTru>>(&es_tru_json),
        extra: parse_or_default::<BTreeMap<String, String>>(&extra_json),
        workflow_status: r.get(28)?,
        last_error: r.get(29)?,
        created_at: r.get(30)?,
        updated_at: r.get(31)?,
    })
}

pub fn get_decision(db: &Db, id: &str) -> AppResult<Decision> {
    let conn = db.pool.get()?;
    let sql = format!("SELECT {COLS} FROM decisions WHERE id=?1 AND deleted_at IS NULL");
    conn.query_row(&sql, [id], map_decision).map_err(|_| AppError::not_found("решение"))
}

pub fn list_decisions(db: &Db, f: &DecisionFilter) -> AppResult<Vec<Decision>> {
    let conn = db.pool.get()?;
    let mut sql = format!("SELECT {COLS} FROM decisions WHERE deleted_at IS NULL");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    let mut n = 0;
    let mut add = |sql: &mut String, clause: &str, val: Box<dyn rusqlite::ToSql>, n: &mut usize| {
        *n += 1;
        sql.push_str(&format!(" AND {}", clause.replace("?", &format!("?{n}"))));
        args.push(val);
    };
    if let Some(v) = f.organization_id.as_ref().filter(|s| !s.is_empty()) {
        add(&mut sql, "organization_id=?", Box::new(v.clone()), &mut n);
    }
    if let Some(v) = f.profile_id.as_ref().filter(|s| !s.is_empty()) {
        add(&mut sql, "profile_id=?", Box::new(v.clone()), &mut n);
    }
    if let Some(v) = f.doc_type_code.as_ref().filter(|s| !s.is_empty()) {
        add(&mut sql, "doc_type_code=?", Box::new(v.clone()), &mut n);
    }
    if let Some(v) = f.workflow_status.as_ref().filter(|s| !s.is_empty()) {
        add(&mut sql, "workflow_status=?", Box::new(v.clone()), &mut n);
    }
    if let Some(v) = f.date_from.as_ref().filter(|s| !s.is_empty()) {
        add(&mut sql, "decision_date>=?", Box::new(v.clone()), &mut n);
    }
    if let Some(v) = f.date_to.as_ref().filter(|s| !s.is_empty()) {
        add(&mut sql, "decision_date<=?", Box::new(v.clone()), &mut n);
    }
    if let Some(v) = f.query.as_ref().filter(|s| !s.is_empty()) {
        n += 1;
        sql.push_str(&format!(" AND decision_number LIKE ?{n}"));
        args.push(Box::new(format!("%{}%", v.trim())));
    }
    n += 1;
    sql.push_str(&format!(" ORDER BY decision_date DESC, decision_number LIMIT ?{n}"));
    args.push(Box::new(f.limit.unwrap_or(500)));
    sql.push_str(&format!(" OFFSET {}", f.offset.unwrap_or(0).max(0)));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter().map(|b| b.as_ref())), map_decision)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

/// Create or update a decision from UI input. Snapshots profile/org values and
/// enforces the immutable-key and measure-id rules.
pub fn upsert_decision(db: &Db, input: &DecisionInput) -> AppResult<Decision> {
    let profile = get_profile(db, &input.profile_id)?;
    let org = get_organization(db, &input.organization_id)?;
    let measure = get_measure(db, &profile.measure_id)?;
    let _citizen = get_citizen(db, &input.recipient_id)?;
    let doc = input.doc_type_code.trim();
    if doc.is_empty() {
        return Err(AppError::validation("Не выбран тип документа"));
    }
    if input.decision_number.trim().is_empty() {
        return Err(AppError::validation("Не заполнен номер решения"));
    }
    let now = now_utc();
    let node = db.node_id()?;
    let conn = db.pool.get()?;

    // Resolve id + immutability.
    let (id, mut status, mut ecp_measure_id) = match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(existing_id) => {
            let existing = get_decision(db, existing_id)?;
            if matches!(existing.workflow_status.as_str(), "exported" | "accepted") {
                return Err(AppError::conflict("Решение выгружено/принято и не подлежит редактированию"));
            }
            if existing.organization_id != input.organization_id
                || existing.decision_number != input.decision_number.trim()
                || existing.action_type_code != input.action_type_code.trim()
                || existing.doc_type_code != doc
            {
                return Err(AppError::new(
                    "E_IMMUTABLE",
                    "Ключевые поля (ОНМСЗ, номер, тип действия, тип документа) после создания не меняются. Удалите черновик и создайте заново.",
                ));
            }
            let status = if existing.workflow_status == "ready" { "draft".to_string() } else { existing.workflow_status.clone() };
            (existing_id.to_string(), status, existing.ecp_measure_id)
        }
        _ => {
            let id = decision_id(uuid::Uuid::parse_str(&input.organization_id)?, input.decision_number.trim(), input.action_type_code.trim());
            (id.to_string(), "draft".to_string(), None)
        }
    };
    status = if status.is_empty() { "draft".into() } else { status };

    // external measure id logic
    let mut measure_code = measure.code.clone();
    let mut local_measure_uuid = profile.local_measure_uuid.clone();
    let mut local_measure_code = profile.local_measure_code.clone();
    let mut local_category_uuid = profile.local_category_uuid.clone();
    let mut local_category_code = profile.local_category_code.clone();

    let external = if doc == "3" {
        match input.external_measure_id.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            Some(v) => Some(v),
            None => Some(external_measure_id(uuid::Uuid::parse_str(&id)?)),
        }
    } else if is_reference_type(doc) {
        if let Some(src_id) = input.source_decision_id.as_ref().filter(|s| !s.is_empty()) {
            let src = get_decision(db, src_id)?;
            if src.doc_type_code != "3" {
                return Err(AppError::validation("Исходное решение должно быть типа 3 (назначение)"));
            }
            measure_code = src.measure_code.clone();
            local_measure_uuid = src.local_measure_uuid.clone();
            local_measure_code = src.local_measure_code.clone();
            local_category_uuid = src.local_category_uuid.clone();
            local_category_code = src.local_category_code.clone();
            if src.ecp_measure_id.is_some() {
                ecp_measure_id = src.ecp_measure_id.clone();
            }
            src.external_measure_id.clone()
        } else {
            input.external_measure_id.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        }
    } else {
        None
    };

    // Never overwrite a non-empty ecp_measure_id with empty.
    if let Some(v) = input.ecp_measure_id.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        ecp_measure_id = Some(v);
    }

    let periods = input.periods.clone().unwrap_or_default();
    let related = input.related.clone().unwrap_or_default();
    let es_tru = input.es_tru.clone().unwrap_or_default();
    let extra = input.extra.clone().unwrap_or_default();
    let tech = input.tech_datetime.clone().unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%dT%H:%M").to_string());
    let historical = input.historical.unwrap_or(false) as i64;

    let periods_json = serde_json::to_string(&periods)?;
    let related_json = serde_json::to_string(&related)?;
    let es_tru_json = serde_json::to_string(&es_tru)?;
    let extra_json = serde_json::to_string(&extra)?;

    let exists: i64 = conn.query_row("SELECT count(*) FROM decisions WHERE id=?1 AND deleted_at IS NULL", [&id], |r| r.get(0))?;
    if exists > 0 {
        conn.execute(
            "UPDATE decisions SET profile_id=?2,recipient_id=?3,measure_code=?4,local_measure_uuid=?5,local_measure_code=?6,local_category_uuid=?7,local_category_code=?8,region_code=?9,oktmo=?10,decision_date=?11,tech_datetime=?12,basis_code=?13,application_ecp_number=?14,form_code=?15,periodicity_code=?16,financing_code=?17,external_measure_id=?18,ecp_measure_id=?19,historical=?20,periods_json=?21,related_json=?22,es_tru_json=?23,extra_json=?24,workflow_status=?25,updated_at=?26,origin_node=?27,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
            params![id, profile.id, input.recipient_id, measure_code, local_measure_uuid, local_measure_code, local_category_uuid, local_category_code, org.region_code, normalize(&org.oktmo), input.decision_date.trim(), tech, normalize(&input.basis_code), normalize(&input.application_ecp_number), normalize(&input.form_code), normalize(&input.periodicity_code), normalize(&input.financing_code), external, ecp_measure_id, historical, periods_json, related_json, es_tru_json, extra_json, status, now, node],
        ).map_err(map_unique_err)?;
    } else {
        conn.execute(
            "INSERT INTO decisions(id,organization_id,profile_id,recipient_id,measure_code,local_measure_uuid,local_measure_code,local_category_uuid,local_category_code,region_code,oktmo,doc_type_code,action_type_code,decision_number,decision_date,tech_datetime,basis_code,application_ecp_number,form_code,periodicity_code,financing_code,external_measure_id,ecp_measure_id,historical,periods_json,related_json,es_tru_json,extra_json,workflow_status,created_at,updated_at,origin_node,rev) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,'draft',?29,?29,?30,1)",
            params![id, input.organization_id, profile.id, input.recipient_id, measure_code, local_measure_uuid, local_measure_code, local_category_uuid, local_category_code, org.region_code, normalize(&org.oktmo), doc, input.action_type_code.trim(), input.decision_number.trim(), input.decision_date.trim(), tech, normalize(&input.basis_code), normalize(&input.application_ecp_number), normalize(&input.form_code), normalize(&input.periodicity_code), normalize(&input.financing_code), external, ecp_measure_id, historical, periods_json, related_json, es_tru_json, extra_json, now, node],
        ).map_err(map_unique_err)?;
    }
    get_decision(db, &id)
}

fn normalize(v: &Option<String>) -> Option<String> {
    v.as_ref().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn map_unique_err(e: rusqlite::Error) -> AppError {
    if let rusqlite::Error::SqliteFailure(err, _) = &e {
        if err.code == rusqlite::ErrorCode::ConstraintViolation {
            return AppError::new("E_DEC_DUPLICATE", "Решение с таким номером, ОНМСЗ и типом действия уже существует (или ИД меры типа 3 не уникален)");
        }
    }
    e.into()
}

pub fn delete_decision(db: &Db, id: &str) -> AppResult<()> {
    let conn = db.pool.get()?;
    let status: String = conn.query_row("SELECT workflow_status FROM decisions WHERE id=?1 AND deleted_at IS NULL", [id], |r| r.get(0))
        .map_err(|_| AppError::not_found("решение"))?;
    if status != "draft" {
        return Err(AppError::conflict("Удалять можно только черновики"));
    }
    conn.execute("UPDATE decisions SET deleted_at=?2,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?])?;
    Ok(())
}

/// Validate a decision against org/citizen; returns blocking errors only.
pub fn decision_errors(db: &Db, d: &Decision) -> AppResult<Vec<crate::domain::models::Issue>> {
    let org = get_organization(db, &d.organization_id)?;
    let issues = validate_decision(d, &org);
    Ok(issues.into_iter().filter(|i| i.severity == crate::domain::models::Severity::Error).collect())
}

/// Move draft→ready when there are no blocking errors.
pub fn mark_ready(db: &Db, id: &str) -> AppResult<Decision> {
    let d = get_decision(db, id)?;
    let errs = decision_errors(db, &d)?;
    if !errs.is_empty() {
        return Err(AppError::new("E_VALIDATION", format!("Нельзя пометить готовым: {} ошибок", errs.len())));
    }
    let conn = db.pool.get()?;
    conn.execute("UPDATE decisions SET workflow_status='ready',updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
        params![id, now_utc(), db.node_id()?])?;
    get_decision(db, id)
}

pub fn set_ecp_measure_id(db: &Db, id: &str, ecp_id: &str) -> AppResult<()> {
    let conn = db.pool.get()?;
    conn.execute("UPDATE decisions SET ecp_measure_id=?2,updated_at=?3,origin_node=?4,rev=rev+1 WHERE id=?1 AND deleted_at IS NULL",
        params![id, ecp_id.trim(), now_utc(), db.node_id()?])?;
    Ok(())
}
