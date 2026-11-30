use std::collections::BTreeMap;

use rusqlite::types::Value as SqlValue;
use serde_json::{Map, Value};

use crate::db::Db;
use crate::error::{AppError, AppResult};

/// Tables that participate in offline sync, parents first.
pub const SYNC_TABLES: &[&str] = &["organizations", "measures", "profiles", "citizens", "decisions", "facts", "classifiers"];

#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncApplyResult {
    pub new: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub tombstone: usize,
    pub conflicts: Vec<String>,
}

fn pk_cols(table: &str) -> &'static [&'static str] {
    if table == "classifiers" { &["kind", "code"] } else { &["id"] }
}

fn j2sql(v: &Value) -> SqlValue {
    match v {
        Value::Null => SqlValue::Null,
        Value::Bool(b) => SqlValue::Integer(*b as i64),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() { SqlValue::Integer(i) } else { SqlValue::Real(n.as_f64().unwrap_or(0.0)) }
        }
        Value::String(s) => SqlValue::Text(s.clone()),
        _ => SqlValue::Null,
    }
}

fn tuple(v: &Value) -> (String, i64, String) {
    (
        v.get("updated_at").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        v.get("rev").and_then(|x| x.as_i64()).unwrap_or(0),
        v.get("origin_node").and_then(|x| x.as_str()).unwrap_or("").to_string(),
    )
}

fn load_local(tx: &rusqlite::Transaction, table: &str, row: &Map<String, Value>) -> AppResult<Option<Map<String, Value>>> {
    let pks = pk_cols(table);
    let where_clause: Vec<String> = pks.iter().enumerate().map(|(i, c)| format!("{c}=?{}", i + 1)).collect();
    let sql = format!("SELECT * FROM {table} WHERE {}", where_clause.join(" AND "));
    let mut stmt = tx.prepare(&sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let vals: Vec<SqlValue> = pks.iter().map(|c| j2sql(row.get(*c).unwrap_or(&Value::Null))).collect();
    let mut rows = stmt.query(rusqlite::params_from_iter(vals))?;
    if let Some(r) = rows.next()? {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), match r.get_ref(i)? {
                rusqlite::types::ValueRef::Null => Value::Null,
                rusqlite::types::ValueRef::Integer(x) => Value::from(x),
                rusqlite::types::ValueRef::Real(x) => Value::from(x),
                rusqlite::types::ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).to_string()),
                rusqlite::types::ValueRef::Blob(_) => Value::Null,
            });
        }
        Ok(Some(m))
    } else {
        Ok(None)
    }
}

fn insert_row(tx: &rusqlite::Transaction, table: &str, row: &Map<String, Value>) -> AppResult<()> {
    let cols: Vec<&String> = row.keys().collect();
    let placeholders: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
    let sql = format!("INSERT INTO {table} ({}) VALUES ({})",
        cols.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(","),
        placeholders.join(","));
    let vals: Vec<SqlValue> = cols.iter().map(|c| j2sql(row.get(*c).unwrap())).collect();
    tx.execute(&sql, rusqlite::params_from_iter(vals))?;
    Ok(())
}

fn update_row(tx: &rusqlite::Transaction, table: &str, row: &Map<String, Value>) -> AppResult<()> {
    let pks = pk_cols(table);
    let non_pk: Vec<&String> = row.keys().filter(|k| !pks.contains(&k.as_str())).collect();
    let set_clause: Vec<String> = non_pk.iter().enumerate().map(|(i, c)| format!("{c}=?{}", i + 1)).collect();
    let mut vals: Vec<SqlValue> = non_pk.iter().map(|c| j2sql(row.get(*c).unwrap())).collect();
    let mut where_parts = Vec::new();
    for (j, pk) in pks.iter().enumerate() {
        let idx = vals.len() + 1;
        where_parts.push(format!("{pk}=?{idx}"));
        vals.push(j2sql(row.get(*pk).unwrap_or(&Value::Null)));
        let _ = j;
    }
    let sql = format!("UPDATE {table} SET {} WHERE {}", set_clause.join(","), where_parts.join(" AND "));
    tx.execute(&sql, rusqlite::params_from_iter(vals))?;
    Ok(())
}

/// Apply merge-safety rules to the incoming row given the local row.
fn apply_guards(table: &str, mut incoming: Map<String, Value>, local: &Map<String, Value>) -> Map<String, Value> {
    match table {
        "decisions" => {
            let lecp = local.get("ecp_measure_id").and_then(|v| v.as_str()).unwrap_or("");
            let iecp = incoming.get("ecp_measure_id").and_then(|v| v.as_str()).unwrap_or("");
            if !lecp.is_empty() && iecp.is_empty() {
                incoming.insert("ecp_measure_id".into(), Value::String(lecp.to_string()));
            }
            // Terminal accepted is never downgraded.
            if local.get("workflow_status").and_then(|v| v.as_str()) == Some("accepted")
                && incoming.get("workflow_status").and_then(|v| v.as_str()) != Some("accepted")
            {
                incoming.insert("workflow_status".into(), Value::String("accepted".into()));
            }
        }
        "facts" => {
            let ls = local.get("workflow_status").and_then(|v| v.as_str()).unwrap_or("");
            let is = incoming.get("workflow_status").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(ls, "accepted" | "annulled") && is != ls {
                incoming.insert("workflow_status".into(), Value::String(ls.to_string()));
            }
        }
        "citizens" => {
            let ls = local.get("verification_state").and_then(|v| v.as_str()).unwrap_or("");
            let is = incoming.get("verification_state").and_then(|v| v.as_str()).unwrap_or("");
            if ls == "accepted" && is != "accepted" {
                let names_same = ["last_name", "first_name", "birth_date", "birth_year"]
                    .iter()
                    .all(|k| local.get(*k) == incoming.get(*k));
                if names_same {
                    incoming.insert("verification_state".into(), Value::String("accepted".into()));
                }
            }
        }
        _ => {}
    }
    incoming
}

pub fn apply(db: &Db, package: &super::package::SyncPackage) -> AppResult<SyncApplyResult> {
    // Refuse packages with a different schema version.
    let incoming_schema = package.manifest.get("schema_version").and_then(|v| v.as_i64()).unwrap_or(-1);
    if incoming_schema != crate::db::CURRENT_SCHEMA_VERSION {
        return Err(AppError::new("E_SYNC_SCHEMA",
            format!("Несовместимая версия схемы пакета: {incoming_schema} (ожидается {})", crate::db::CURRENT_SCHEMA_VERSION)));
    }
    let mut conn = db.pool.get()?;
    conn.execute_batch("PRAGMA defer_foreign_keys=ON;")?;
    let tx = conn.transaction()?;
    let mut result = SyncApplyResult::default();

    for (table, rowv) in &package.rows {
        let row = match rowv.as_object() { Some(m) => m.clone(), None => continue };
        let local = load_local(&tx, table, &row)?;
        match local {
            None => {
                insert_row(&tx, table, &row)?;
                result.new += 1;
                if row.get("deleted_at").map(|v| !v.is_null()).unwrap_or(false) {
                    result.tombstone += 1;
                }
            }
            Some(local_row) => {
                let (iu, ir, io) = tuple(rowv);
                let lut = (
                    local_row.get("updated_at").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    local_row.get("rev").and_then(|v| v.as_i64()).unwrap_or(0),
                    local_row.get("origin_node").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                );
                if (iu.clone(), ir, io.clone()) <= lut {
                    result.unchanged += 1;
                    continue;
                }
                // Different non-empty ecp_measure_id on decisions is a hard conflict.
                if table == "decisions" {
                    let lecp = local_row.get("ecp_measure_id").and_then(|v| v.as_str()).unwrap_or("");
                    let iecp = row.get("ecp_measure_id").and_then(|v| v.as_str()).unwrap_or("");
                    if !lecp.is_empty() && !iecp.is_empty() && lecp != iecp {
                        result.conflicts.push(format!("Решение {}: конфликт ИД меры ЕЦП ({lecp} vs {iecp})", row.get("id").and_then(|v| v.as_str()).unwrap_or("")));
                        continue;
                    }
                }
                let guarded = apply_guards(table, row.clone(), &local_row);
                if guarded.get("deleted_at").map(|v| !v.is_null()).unwrap_or(false)
                    && local_row.get("deleted_at").map(|v| v.is_null()).unwrap_or(true)
                {
                    result.tombstone += 1;
                }
                update_row(&tx, table, &guarded)?;
                result.updated += 1;
            }
        }
    }

    let violations: i64 = tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0)).unwrap_or(0);
    if violations > 0 {
        tx.rollback()?;
        return Err(AppError::new("E_SYNC_FK", format!("Нарушены внешние ключи после слияния ({violations})")));
    }
    tx.commit()?;

    // Journal.
    let counts = serde_json::to_string(&result)?;
    let _ = db.pool.get()?.execute(
        "INSERT INTO sync_packages(id,direction,peer_node,file_name,counts_json,conflicts_json,created_at) VALUES(?1,'import',?2,'',?3,?4,?5)",
        rusqlite::params![
            uuid::Uuid::new_v4().to_string(),
            package.manifest.get("node_id").and_then(|v| v.as_str()).unwrap_or(""),
            counts,
            serde_json::to_string(&result.conflicts).unwrap_or_default(),
            crate::db::now_utc()
        ],
    );
    Ok(result)
}

/// Preview merge counts without applying.
#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPreview {
    pub new: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub tombstone: usize,
    pub conflicts: Vec<String>,
    pub tables: BTreeMap<String, usize>,
}

pub fn preview(db: &Db, package: &super::package::SyncPackage) -> AppResult<SyncPreview> {
    let incoming_schema = package.manifest.get("schema_version").and_then(|v| v.as_i64()).unwrap_or(-1);
    if incoming_schema != crate::db::CURRENT_SCHEMA_VERSION {
        return Err(AppError::new("E_SYNC_SCHEMA", format!("Несовместимая версия схемы пакета: {incoming_schema}")));
    }
    let conn = db.pool.get()?;
    let mut p = SyncPreview::default();
    for (table, rowv) in &package.rows {
        *p.tables.entry(table.clone()).or_insert(0) += 1;
        let row = match rowv.as_object() { Some(m) => m.clone(), None => continue };
        let local = {
            let pks = pk_cols(table);
            let where_clause: Vec<String> = pks.iter().enumerate().map(|(i, c)| format!("{c}=?{}", i + 1)).collect();
            let sql = format!("SELECT * FROM {table} WHERE {}", where_clause.join(" AND "));
            let mut stmt = conn.prepare(&sql)?;
            let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
            let vals: Vec<SqlValue> = pks.iter().map(|c| j2sql(row.get(*c).unwrap_or(&Value::Null))).collect();
            let mut rows = stmt.query(rusqlite::params_from_iter(vals))?;
            if let Some(r) = rows.next()? {
                let mut m = Map::new();
                for (i, n) in names.iter().enumerate() {
                    m.insert(n.clone(), match r.get_ref(i)? {
                        rusqlite::types::ValueRef::Null => Value::Null,
                        rusqlite::types::ValueRef::Integer(x) => Value::from(x),
                        rusqlite::types::ValueRef::Real(x) => Value::from(x),
                        rusqlite::types::ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).to_string()),
                        rusqlite::types::ValueRef::Blob(_) => Value::Null,
                    });
                }
                Some(m)
            } else { None }
        };
        match local {
            None => p.new += 1,
            Some(local_row) => {
                let (iu, ir, io) = tuple(rowv);
                let lut = (
                    local_row.get("updated_at").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    local_row.get("rev").and_then(|v| v.as_i64()).unwrap_or(0),
                    local_row.get("origin_node").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                );
                if (iu, ir, io) <= lut { p.unchanged += 1; } else { p.updated += 1; }
            }
        }
    }
    Ok(p)
}
