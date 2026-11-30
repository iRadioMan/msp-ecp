use std::path::Path;

use rusqlite::params;

use crate::db::{now_utc, Db};
use crate::error::{AppError, AppResult};
use crate::import::protocol::{parse, ParsedProtocol, RowStatus};

use super::common::require_central;
use super::exports::{get_batch, list_batch_items};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolRowView {
    pub raw_index: usize,
    pub matched: bool,
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub record_guid: Option<String>,
    pub status: RowStatus,
    pub error_text: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolPreview {
    pub mode_used: String,
    pub has_status: bool,
    pub rows: Vec<ProtocolRowView>,
    pub matched: usize,
    pub unmatched: usize,
    pub batch_items: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtocolApplyResult {
    pub accepted: usize,
    pub rejected: usize,
    pub pending: usize,
    pub batch_status: String,
    pub messages: Vec<String>,
}

struct ItemRef {
    id: String,
    entity_type: String,
    entity_id: String,
    record_guid: String,
}

fn load_items(db: &Db, batch_id: &str) -> AppResult<Vec<ItemRef>> {
    Ok(list_batch_items(db, batch_id)?
        .into_iter()
        .map(|i| ItemRef { id: i.id, entity_type: i.entity_type, entity_id: i.entity_id, record_guid: i.record_guid })
        .collect())
}

fn resolve_item(db: &Db, items: &[ItemRef], row: &crate::import::protocol::ProtocolRow) -> Option<usize> {
    // 1. By record GUID.
    if let Some(g) = row.record_guid.as_ref() {
        let gl = g.to_lowercase();
        if let Some(pos) = items.iter().position(|it| it.record_guid.to_lowercase() == gl) {
            return Some(pos);
        }
    }
    let conn = match db.pool.get() { Ok(c) => c, Err(_) => return None };
    // 2. By decision number + SNILS.
    if let (Some(num), Some(snils)) = (row.decision_number.as_ref(), row.snils.as_ref()) {
        let mut stmt = conn.prepare(
            "SELECT ei.rowid FROM export_items ei JOIN decisions d ON ei.entity_id=d.id JOIN citizens c ON d.recipient_id=c.id WHERE ei.entity_type='decision' AND d.decision_number=?1 AND c.snils=?2").ok()?;
        if let Ok(rowid) = stmt.query_row(params![num, snils], |r| r.get::<_, i64>(0)) {
            if let Some(pos) = items.iter().position(|it| it.id == format!("{}", rowid)) { return Some(pos); }
        }
        // The entity_id match (rowid trick may differ); fall back to scan.
        for (pos, it) in items.iter().enumerate() {
            if let Ok(d) = super::decisions::get_decision(db, &it.entity_id) {
                if &d.decision_number == num {
                    if let Ok(c) = super::citizens::get_citizen(db, &d.recipient_id) {
                        if &c.snils == snils { return Some(pos); }
                    }
                }
            }
        }
    }
    // 3. By SNILS + period for facts.
    if let Some(snils) = row.snils.as_ref() {
        for (pos, it) in items.iter().enumerate() {
            if it.entity_type == "fact" {
                if let Ok(f) = super::facts::get_fact(db, &it.entity_id) {
                    if let Ok(c) = super::citizens::get_citizen(db, &f.recipient_id) {
                        if &c.snils == snils { return Some(pos); }
                    }
                }
            }
        }
    }
    None
}

fn choose_mode(mode: &str, parsed: &ParsedProtocol, items_len: usize) -> String {
    match mode {
        "auto" => {
            if parsed.has_status {
                "per_row".into()
            } else if parsed.rows.iter().any(|r| r.error_text.is_some()) {
                "errors_only".into()
            } else if parsed.rows.is_empty() {
                "all_accepted".into()
            } else {
                "per_row".into()
            }
        }
        m => m.to_string(),
    }
}

pub fn preview(db: &Db, batch_id: &str, path: &Path, mode: &str) -> AppResult<ProtocolPreview> {
    let _ = get_batch(db, batch_id)?;
    let items = load_items(db, batch_id)?;
    let parsed = parse(path)?;
    let mode_used = choose_mode(mode, &parsed, items.len());
    let mut views = Vec::new();
    let mut matched = 0;
    for row in &parsed.rows {
        let resolved = resolve_item(db, &items, row);
        if resolved.is_some() { matched += 1; }
        views.push(ProtocolRowView {
            raw_index: row.raw_index,
            matched: resolved.is_some(),
            entity_type: resolved.map(|p| items[p].entity_type.clone()),
            entity_id: resolved.map(|p| items[p].entity_id.clone()),
            record_guid: row.record_guid.clone(),
            status: row.status,
            error_text: row.error_text.clone(),
        });
    }
    let unmatched = parsed.rows.len() - matched;
    Ok(ProtocolPreview {
        mode_used,
        has_status: parsed.has_status,
        rows: views,
        matched,
        unmatched,
        batch_items: items.len(),
    })
}

pub fn apply(db: &Db, batch_id: &str, path: &Path, mode: &str) -> AppResult<ProtocolApplyResult> {
    require_central(db)?;
    let _ = get_batch(db, batch_id)?;
    let items = load_items(db, batch_id)?;
    let parsed = parse(path)?;
    let mode_used = choose_mode(mode, &parsed, items.len());
    let now = now_utc();
    let node = db.node_id()?;
    let mut conn = db.pool.get()?;

    // Resolve per-item decision.
    #[derive(Clone)]
    enum Decision { Accepted, Rejected(String), Pending }
    let mut decisions: Vec<Decision> = vec![Decision::Pending; items.len()];
    let mut ecp_by_item: Vec<Option<String>> = vec![None; items.len()];
    let mut messages = Vec::new();

    match mode_used.as_str() {
        "all_accepted" => {
            for d in decisions.iter_mut() { *d = Decision::Accepted; }
            for (i, row) in parsed.rows.iter().enumerate() {
                if let Some(pos) = resolve_item(db, &items, row) {
                    if let Some(e) = &row.ecp_id { ecp_by_item[pos] = Some(e.clone()); }
                }
                let _ = i;
            }
        }
        "errors_only" => {
            // Rows present in file are rejected; all others accepted.
            for d in decisions.iter_mut() { *d = Decision::Accepted; }
            for row in &parsed.rows {
                if let Some(pos) = resolve_item(db, &items, row) {
                    let msg = row.error_text.clone().unwrap_or_else(|| "Отклонено (протокол)".to_string());
                    decisions[pos] = Decision::Rejected(msg);
                }
            }
        }
        "per_row" => {
            for row in &parsed.rows {
                match resolve_item(db, &items, row) {
                    Some(pos) => {
                        match row.status {
                            RowStatus::Accepted => {
                                decisions[pos] = Decision::Accepted;
                                if let Some(e) = &row.ecp_id { ecp_by_item[pos] = Some(e.clone()); }
                            }
                            RowStatus::Rejected => {
                                let msg = row.error_text.clone().unwrap_or_else(|| "Отклонено (протокол)".to_string());
                                decisions[pos] = Decision::Rejected(msg);
                            }
                            RowStatus::Unknown => {
                                messages.push(format!("Строка {}: статус не распознан — пропущена", row.raw_index));
                            }
                        }
                    }
                    None => messages.push(format!("Строка {}: запись не сопоставлена с пакетом — пропущена", row.raw_index)),
                }
            }
        }
        other => return Err(AppError::validation(format!("Неизвестный режим протокола: {other}"))),
    }

    let mut accepted = 0;
    let mut rejected = 0;
    let mut pending = 0;
    let tx = conn.transaction()?;
    for (pos, item) in items.iter().enumerate() {
        match &decisions[pos] {
            Decision::Accepted => {
                accepted += 1;
                tx.execute("UPDATE export_items SET item_status='accepted',ecp_id=COALESCE(?2,ecp_id),updated_at=?3 WHERE id=?1",
                    params![item.id, ecp_by_item[pos], now])?;
                if item.entity_type == "decision" {
                    if let Some(e) = &ecp_by_item[pos] {
                        tx.execute("UPDATE decisions SET workflow_status='accepted',ecp_measure_id=?2,last_error=NULL,updated_at=?3,origin_node=?4,rev=rev+1 WHERE id=?1",
                            params![item.entity_id, e, now, node])?;
                    } else {
                        tx.execute("UPDATE decisions SET workflow_status='accepted',last_error=NULL,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
                            params![item.entity_id, now, node])?;
                    }
                    if let Ok(d) = super::decisions::get_decision(db, &item.entity_id) {
                        tx.execute("UPDATE citizens SET verification_state='accepted',verification_error=NULL,verified_at=?2,updated_at=?2 WHERE id=?1",
                            params![d.recipient_id, now])?;
                    }
                } else {
                    tx.execute("UPDATE facts SET workflow_status='accepted',last_error=NULL,updated_at=?2,origin_node=?3,rev=rev+1 WHERE id=?1",
                        params![item.entity_id, now, node])?;
                }
            }
            Decision::Rejected(msg) => {
                rejected += 1;
                tx.execute("UPDATE export_items SET item_status='rejected',error_text=?2,updated_at=?3 WHERE id=?1",
                    params![item.id, msg, now])?;
                if item.entity_type == "decision" {
                    tx.execute("UPDATE decisions SET workflow_status='rejected',last_error=?2,updated_at=?3,origin_node=?4,rev=rev+1 WHERE id=?1",
                        params![item.entity_id, msg, now, node])?;
                    if let Ok(d) = super::decisions::get_decision(db, &item.entity_id) {
                        let low = msg.to_lowercase();
                        if low.contains("снилс") || low.contains("фио") || low.contains("рожден") {
                            tx.execute("UPDATE citizens SET verification_state='failed',verification_error=?2,updated_at=?3 WHERE id=?1",
                                params![d.recipient_id, msg, now])?;
                        }
                    }
                } else {
                    tx.execute("UPDATE facts SET workflow_status='rejected',last_error=?2,updated_at=?3,origin_node=?4,rev=rev+1 WHERE id=?1",
                        params![item.entity_id, msg, now, node])?;
                }
            }
            Decision::Pending => pending += 1,
        }
    }
    let batch_status = if pending > 0 {
        "uploaded"
    } else if rejected == 0 {
        "accepted"
    } else if accepted == 0 {
        "failed"
    } else {
        "partially_accepted"
    };
    tx.execute("UPDATE export_batches SET workflow_status=?2,protocol_imported_at=?3,uploaded_at=COALESCE(uploaded_at,?3) WHERE id=?1",
        params![batch_id, batch_status, now])?;
    tx.commit()?;

    // Save a copy of the protocol file alongside.
    let _ = std::fs::copy(path, db.data_dir.join("protocols").join(format!(
        "{batch_id}.{}",
        path.extension().and_then(|e| e.to_str()).unwrap_or("bin")
    )));

    Ok(ProtocolApplyResult { accepted, rejected, pending, batch_status: batch_status.to_string(), messages })
}

/// Import measure IDs from a two-column file (Номер решения / ID меры ЕЦП).
pub fn import_measure_ids(db: &Db, path: &Path, org_id: &str) -> AppResult<usize> {
    require_central(db)?;
    let table = crate::import::excel::read_table_strings(path)?;
    if table.is_empty() {
        return Err(AppError::validation("Файл пуст"));
    }
    let headers: Vec<String> = table[0].iter().map(|s| crate::import::excel::norm_header(s)).collect();
    let c_num = headers.iter().position(|h| h.contains("номер") || h == "решение");
    let c_id = headers.iter().position(|h| h.contains("идмеры") || h.contains("idмеры") || h.contains("идентификатор"));
    let (c_num, c_id) = match (c_num, c_id) {
        (Some(a), Some(b)) => (a, b),
        _ => return Err(AppError::validation("Ожидаются колонки «Номер решения» и «ID меры ЕЦП»")),
    };
    let conn = db.pool.get()?;
    let now = now_utc();
    let node = db.node_id()?;
    let mut count = 0;
    for row in table.iter().skip(1) {
        let num = row.get(c_num).map(|s| s.trim()).unwrap_or("");
        let eid = row.get(c_id).map(|s| s.trim()).unwrap_or("");
        if num.is_empty() || eid.is_empty() { continue; }
        let affected = conn.execute(
            "UPDATE decisions SET ecp_measure_id=?3,updated_at=?4,origin_node=?5,rev=rev+1 WHERE organization_id=?1 AND decision_number=?2 AND deleted_at IS NULL",
            params![org_id, num, eid, now, node],
        )?;
        if affected > 0 {
            // Unblock draft/ready/rejected facts of that decision (single statement).
            conn.execute(
                "UPDATE facts SET ecp_measure_id=?5,updated_at=?4,origin_node=?3,rev=rev+1 WHERE workflow_status IN ('draft','ready','rejected') AND decision_id IN (SELECT id FROM decisions WHERE organization_id=?1 AND decision_number=?2 AND deleted_at IS NULL)",
                params![org_id, num, node, now, eid],
            )?;
            count += 1;
        }
    }
    Ok(count)
}
