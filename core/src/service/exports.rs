use std::collections::BTreeSet;
use std::path::Path;

use rusqlite::{params, Row};

use crate::csv::decisions::{base_row as dec_base_row, build_decision_rows, DecisionExportItem};
use crate::csv::facts::{base_row as fact_base_row, build_fact_row, FactExportItem};
use crate::csv::writer::write_package;
use crate::db::{now_utc, Db};
use crate::domain::csv_spec::{facts_columns, decisions_columns, CsvOptions, DateFmt};
use crate::domain::ids::new_guid;
use crate::domain::models::{Decision, ExportBatch, ExportItem, Fact, Issue, Severity};
use crate::error::{AppError, AppResult};

use super::citizens::get_citizen;
use super::common::require_central;
use super::decisions::{get_decision, decision_errors};
use super::dictionaries::{get_organization};

pub fn csv_options(db: &Db) -> AppResult<CsvOptions> {
    let sep = db.get_setting_or("csv_separator", ",")?;
    let df = db.get_setting_or("csv_date_format", "dd.MM.yyyy")?;
    Ok(CsvOptions {
        separator: if sep.trim() == ";" { b';' } else { b',' },
        date_fmt: DateFmt::from_setting(&df),
    })
}

#[derive(Debug, Clone, serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preflight {
    pub kind: String,
    pub count: usize,
    pub estimated_bytes: u64,
    pub issues: Vec<Issue>,
    pub entity_ids: Vec<String>,
}

fn collect_decisions(db: &Db, org_ids: &[String], entity_ids: &Option<Vec<String>>) -> AppResult<Vec<Decision>> {
    if let Some(ids) = entity_ids {
        let mut out = Vec::new();
        for id in ids {
            out.push(get_decision(db, id)?);
        }
        Ok(out)
    } else {
        let conn = db.pool.get()?;
        let mut out = Vec::new();
        for org in org_ids {
            let mut stmt = conn.prepare(
                "SELECT id FROM decisions WHERE deleted_at IS NULL AND organization_id=?1 AND workflow_status IN ('draft','ready') ORDER BY decision_date, decision_number")?;
            let ids: Vec<String> = stmt.query_map([org], |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?;
            for id in ids { out.push(get_decision(db, &id)?); }
        }
        Ok(out)
    }
}

fn collect_facts(db: &Db, org_ids: &[String], entity_ids: &Option<Vec<String>>) -> AppResult<Vec<Fact>> {
    if let Some(ids) = entity_ids {
        let mut out = Vec::new();
        for id in ids { out.push(super::facts::get_fact(db, id)?); }
        Ok(out)
    } else {
        let conn = db.pool.get()?;
        let mut out = Vec::new();
        for org in org_ids {
            let mut stmt = conn.prepare(
                "SELECT id FROM facts WHERE deleted_at IS NULL AND organization_id=?1 AND workflow_status IN ('draft','ready') ORDER BY period_from")?;
            let ids: Vec<String> = stmt.query_map([org], |r| r.get(0))?.collect::<Result<Vec<_>, _>>()?;
            for id in ids { out.push(super::facts::get_fact(db, &id)?); }
        }
        Ok(out)
    }
}

pub fn export_preview(db: &Db, kind: &str, org_ids: &[String], entity_ids: Option<Vec<String>>) -> AppResult<Preflight> {
    let mut issues = Vec::new();
    let mut providers = BTreeSet::new();
    let mut ids = Vec::new();
    let mut count = 0usize;
    if kind == "decisions" {
        let decisions = collect_decisions(db, org_ids, &entity_ids)?;
        count = decisions.len();
        for d in &decisions {
            ids.push(d.id.clone());
            if let Ok(org) = get_organization(db, &d.organization_id) { providers.insert(org.provider_id.clone()); }
            issues.extend(decision_errors(db, d)?.into_iter().map(|mut i| { i.entity_type = "decision".into(); i.entity_id = d.id.clone(); i }));
        }
    } else {
        let facts = collect_facts(db, org_ids, &entity_ids)?;
        count = facts.len();
        for f in &facts {
            ids.push(f.id.clone());
            if let Ok(org) = get_organization(db, &f.organization_id) { providers.insert(org.provider_id.clone()); }
            if let Ok(d) = get_decision(db, &f.decision_id) {
                let i = crate::domain::validation::validate_fact(f, &d);
                issues.extend(i.into_iter().map(|mut x| { x.entity_type = "fact".into(); x.entity_id = f.id.clone(); x }));
            }
        }
    }
    if providers.len() > 1 {
        issues.push(Issue::error("batch", "", "E_PACKAGE_PROVIDER", "В пакет входят ОНМСЗ с разными ПоставщикИнформации"));
    }
    if count == 0 {
        issues.push(Issue::error("batch", "", "E_PACKAGE_COUNT", "Пакет пуст"));
    }
    let estimated = (count as u64) * 2000;
    if estimated > 20 * 1024 * 1024 {
        issues.push(Issue::error("batch", "", "E_PACKAGE_SIZE", "Оценка размера пакета превышает 20 МБ"));
    }
    Ok(Preflight { kind: kind.to_string(), count, estimated_bytes: estimated, issues, entity_ids: ids })
}

pub fn export_create(db: &Db, kind: &str, org_ids: &[String], entity_ids: Option<Vec<String>>, out_dir: &Path) -> AppResult<ExportBatch> {
    require_central(db)?;
    let pre = export_preview(db, kind, org_ids, entity_ids.clone())?;
    let errors: Vec<&Issue> = pre.issues.iter().filter(|i| i.severity == Severity::Error).collect();
    if !errors.is_empty() {
        return Err(AppError::new("E_EXPORT_BLOCKED", format!("Выгрузка заблокирована: {} ошибок", errors.len()))
            .with_details(errors.iter().map(|e| format!("{}: {}", e.code, e.message)).collect::<Vec<_>>().join("; ")));
    }
    if pre.count == 0 {
        return Err(AppError::new("E_PACKAGE_COUNT", "Пакет пуст"));
    }
    let batch_id = uuid::Uuid::new_v4().to_string();
    let opts = csv_options(db)?;

    // Determine provider id (all orgs share one).
    let mut provider_id = String::new();
    for org in org_ids {
        let o = get_organization(db, org)?;
        provider_id = o.provider_id.clone();
        break;
    }

    let mut items: Vec<(String, String, String)> = Vec::new(); // (entity_type, entity_id, record_guid)
    let mut rows: Vec<std::collections::BTreeMap<String, String>> = Vec::new();

    if kind == "decisions" {
        let decisions = collect_decisions(db, org_ids, &entity_ids)?;
        rows.push(dec_base_row(&provider_id, &batch_id, decisions.len()));
        for d in &decisions {
            let org = get_organization(db, &d.organization_id)?;
            let cit = get_citizen(db, &d.recipient_id)?;
            let guid = new_guid();
            let item = DecisionExportItem { decision: d, organization: &org, recipient: &cit, record_guid: &guid };
            rows.extend(build_decision_rows(&item, &opts));
            items.push(("decision".to_string(), d.id.clone(), guid));
        }
        let header = decisions_columns();
        let fname = format!("decisions-{batch_id}.csv");
        let file = write_package(out_dir, &fname, opts.separator, &header, &rows)?;
        finalize_batch(db, &batch_id, kind, &provider_id, org_ids, None, None, &file, &items, "decision")?;
    } else {
        let facts = collect_facts(db, org_ids, &entity_ids)?;
        rows.push(fact_base_row(&provider_id, &batch_id, facts.len()));
        for f in &facts {
            let org = get_organization(db, &f.organization_id)?;
            let cit = get_citizen(db, &f.recipient_id)?;
            let d = get_decision(db, &f.decision_id)?;
            let guid = new_guid();
            let item = FactExportItem { fact: f, organization: &org, recipient: &cit, decision: &d, record_guid: &guid };
            rows.push(build_fact_row(&item, &opts, &batch_id));
            items.push(("fact".to_string(), f.id.clone(), guid));
        }
        let header = facts_columns();
        let fname = format!("facts-{batch_id}.csv");
        let file = write_package(out_dir, &fname, opts.separator, &header, &rows)?;
        finalize_batch(db, &batch_id, kind, &provider_id, org_ids, None, None, &file, &items, "fact")?;
    }
    get_batch(db, &batch_id)
}

#[allow(clippy::too_many_arguments)]
fn finalize_batch(
    db: &Db,
    batch_id: &str,
    kind: &str,
    provider_id: &str,
    org_ids: &[String],
    period_from: Option<&str>,
    period_to: Option<&str>,
    file: &crate::csv::writer::ExportFile,
    items: &[(String, String, String)],
    entity_type: &str,
) -> AppResult<()> {
    let now = now_utc();
    let node = db.node_id()?;
    let mut conn = db.pool.get()?;
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO export_batches(id,kind,provider_id,scope_org_ids_json,period_from,period_to,file_path,file_name,file_sha256,row_count,workflow_status,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,'generated',?11)",
        params![batch_id, kind, provider_id, serde_json::to_string(org_ids)?, period_from, period_to, file.path, file.file_name, file.sha256, file.row_count as i64, now],
    )?;
    for (_etype, eid, guid) in items {
        let iid = uuid::Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO export_items(id,batch_id,entity_type,entity_id,record_guid,item_status,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,'pending',?6,?6)",
            params![iid, batch_id, entity_type, eid, guid, now],
        )?;
        if entity_type == "decision" {
            tx.execute("UPDATE decisions SET workflow_status='exported',updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
                params![eid, now, node])?;
        } else {
            tx.execute("UPDATE facts SET workflow_status='exported',updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
                params![eid, now, node])?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn map_batch(r: &Row) -> rusqlite::Result<ExportBatch> {
    let scope: String = r.get(3)?;
    Ok(ExportBatch {
        id: r.get(0)?,
        kind: r.get(1)?,
        provider_id: r.get(2)?,
        scope_org_ids: serde_json::from_str(&scope).unwrap_or_default(),
        period_from: r.get(4)?,
        period_to: r.get(5)?,
        file_path: r.get(6)?,
        file_name: r.get(7)?,
        file_sha256: r.get(8)?,
        row_count: r.get(9)?,
        workflow_status: r.get(10)?,
        created_at: r.get(11)?,
        uploaded_at: r.get(12)?,
        protocol_imported_at: r.get(13)?,
        notes: r.get(14)?,
    })
}

pub fn get_batch(db: &Db, id: &str) -> AppResult<ExportBatch> {
    let conn = db.pool.get()?;
    conn.query_row(
        "SELECT id,kind,provider_id,scope_org_ids_json,period_from,period_to,file_path,file_name,file_sha256,row_count,workflow_status,created_at,uploaded_at,protocol_imported_at,notes FROM export_batches WHERE id=?1",
        [id], map_batch).map_err(|_| AppError::not_found("пакет выгрузки"))
}

pub fn list_batches(db: &Db) -> AppResult<Vec<ExportBatch>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT id,kind,provider_id,scope_org_ids_json,period_from,period_to,file_path,file_name,file_sha256,row_count,workflow_status,created_at,uploaded_at,protocol_imported_at,notes FROM export_batches ORDER BY created_at DESC")?;
    let rows = stmt.query_map([], map_batch)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn map_item(r: &Row) -> rusqlite::Result<ExportItem> {
    Ok(ExportItem {
        id: r.get(0)?,
        batch_id: r.get(1)?,
        entity_type: r.get(2)?,
        entity_id: r.get(3)?,
        record_guid: r.get(4)?,
        item_status: r.get(5)?,
        ecp_id: r.get(6)?,
        error_text: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

pub fn list_batch_items(db: &Db, batch_id: &str) -> AppResult<Vec<ExportItem>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT id,batch_id,entity_type,entity_id,record_guid,item_status,ecp_id,error_text,created_at,updated_at FROM export_items WHERE batch_id=?1 ORDER BY created_at")?;
    let rows = stmt.query_map([batch_id], map_item)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn mark_uploaded(db: &Db, batch_id: &str) -> AppResult<()> {
    let conn = db.pool.get()?;
    conn.execute("UPDATE export_batches SET workflow_status='uploaded',uploaded_at=?2 WHERE id=?1 AND workflow_status='generated'",
        params![batch_id, now_utc()])?;
    Ok(())
}

pub fn mark_failed(db: &Db, batch_id: &str) -> AppResult<()> {
    require_central(db)?;
    let batch = get_batch(db, batch_id)?;
    let conn = db.pool.get()?;
    let accepted: i64 = conn.query_row("SELECT count(*) FROM export_items WHERE batch_id=?1 AND item_status='accepted'", [batch_id], |r| r.get(0))?;
    if accepted > 0 {
        return Err(AppError::conflict("Нельзя пометить пакет неуспешным: есть принятые записи"));
    }
    let now = now_utc();
    let node = db.node_id()?;
    let mut ids = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT entity_type,entity_id FROM export_items WHERE batch_id=?1")?;
        let rows = stmt.query_map([batch_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows { ids.push(row?); }
    }
    conn.execute("UPDATE export_batches SET workflow_status='failed' WHERE id=?1", [batch_id])?;
    for (etype, eid) in ids {
        let table = if etype == "decision" { "decisions" } else { "facts" };
        conn.execute(&format!("UPDATE {table} SET workflow_status='ready',updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1 AND workflow_status='exported'"),
            params![eid, now, node])?;
    }
    let _ = batch;
    Ok(())
}

pub fn mark_accepted_all(db: &Db, batch_id: &str) -> AppResult<()> {
    require_central(db)?;
    let now = now_utc();
    let node = db.node_id()?;
    let mut conn = db.pool.get()?;
    let mut ids = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT entity_type,entity_id FROM export_items WHERE batch_id=?1")?;
        let rows = stmt.query_map([batch_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows { ids.push(row?); }
    }
    let tx = conn.transaction()?;
    tx.execute("UPDATE export_items SET item_status='accepted',updated_at=?2 WHERE batch_id=?1 AND item_status<>'accepted'", params![batch_id, now])?;
    tx.execute("UPDATE export_batches SET workflow_status='accepted',protocol_imported_at=?2 WHERE id=?1", params![batch_id, now])?;
    for (etype, eid) in ids {
        if etype == "decision" {
            tx.execute("UPDATE decisions SET workflow_status='accepted',updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1", params![eid, now, node])?;
        } else {
            tx.execute("UPDATE facts SET workflow_status='accepted',updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1", params![eid, now, node])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Retry only the rejected items of a batch: new batch, new record GUIDs.
pub fn retry_rejected(db: &Db, batch_id: &str, out_dir: &Path) -> AppResult<ExportBatch> {
    require_central(db)?;
    let old = get_batch(db, batch_id)?;
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT entity_type,entity_id FROM export_items WHERE batch_id=?1 AND item_status='rejected'")?;
    let rejected: Vec<(String, String)> = stmt.query_map([batch_id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    if rejected.is_empty() {
        return Err(AppError::validation("В пакете нет отклонённых записей"));
    }
    let entity_ids: Vec<String> = rejected.iter().map(|(_, e)| e.clone()).collect();
    export_create(db, &old.kind, &old.scope_org_ids, Some(entity_ids), out_dir)
}
