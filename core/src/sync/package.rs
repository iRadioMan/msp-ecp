use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use rusqlite::types::ValueRef;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::db::Db;
use crate::error::{AppError, AppResult};

use super::merge::SYNC_TABLES;

pub fn hex_sha256(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn value_ref_to_json(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).to_string()),
        ValueRef::Blob(_) => Value::Null,
    }
}

fn table_rows(db: &Db, table: &str, filter: Option<&str>, filter_arg: Option<&str>) -> AppResult<Vec<Value>> {
    let conn = db.pool.get()?;
    let sql = match (filter, filter_arg) {
        (Some(col), Some(_)) => format!("SELECT * FROM {table} WHERE {col}=?1"),
        _ => format!("SELECT * FROM {table}"),
    };
    let mut stmt = conn.prepare(&sql)?;
    let names: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
    let mapper = |r: &rusqlite::Row| -> rusqlite::Result<Value> {
        let mut m = Map::new();
        for (i, n) in names.iter().enumerate() {
            m.insert(n.clone(), value_ref_to_json(r.get_ref(i)?));
        }
        Ok(Value::Object(m))
    };
    let mut out = Vec::new();
    match filter_arg {
        Some(a) => {
            let it = stmt.query_map([a], mapper)?;
            for r in it { out.push(r?); }
        }
        None => {
            let it = stmt.query_map([], mapper)?;
            for r in it { out.push(r?); }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncExport {
    pub file_name: String,
    pub path: String,
    pub sha256: String,
    pub node_id: String,
    pub counts: BTreeMap<String, usize>,
    pub conflicts: Vec<String>,
}

pub fn export(db: &Db, out_dir: &Path, passphrase: &str, scope_org_ids: &[String]) -> AppResult<SyncExport> {
    if passphrase.is_empty() {
        return Err(AppError::validation("Парольная фраза обмена обязательна"));
    }
    let node_id = db.node_id()?;
    let schema_version = crate::db::CURRENT_SCHEMA_VERSION;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut lines: Vec<String> = Vec::new();

    let scope_json = serde_json::to_string(scope_org_ids)?;
    let scope_org = if scope_org_ids.is_empty() { None } else { Some(scope_org_ids) };

    // Table collection order matters for foreign keys: parents first.
    let mut all_rows: Vec<(String, Vec<Value>)> = Vec::new();
    all_rows.push(("organizations".into(), collect_orgs(db, scope_org)?));
    all_rows.push(("measures".into(), table_rows(db, "measures", None, None)?));
    all_rows.push(("profiles".into(), collect_by_org(db, "profiles", scope_org)?));
    all_rows.push(("citizens".into(), table_rows(db, "citizens", None, None)?));
    all_rows.push(("decisions".into(), collect_by_org(db, "decisions", scope_org)?));
    all_rows.push(("facts".into(), collect_by_org(db, "facts", scope_org)?));
    all_rows.push(("classifiers".into(), table_rows(db, "classifiers", None, None)?));

    // Manifest first.
    let manifest = json!({
        "format": "msp-sync",
        "version": 1,
        "schema_version": schema_version,
        "node_id": node_id,
        "app_version": env!("CARGO_PKG_VERSION"),
        "created_at": crate::db::now_utc(),
        "scope": { "org_ids": scope_json },
        "counts": {},
    });
    lines.push(serde_json::to_string(&manifest)?);
    for (table, rows) in &all_rows {
        counts.insert(table.clone(), rows.len());
        for r in rows {
            lines.push(serde_json::to_string(&json!({ "t": table, "r": r }))?);
        }
    }

    // gzip then age passphrase.
    let text = lines.join("\n");
    let mut gz = Vec::new();
    {
        let mut enc = GzEncoder::new(&mut gz, Compression::default());
        enc.write_all(text.as_bytes())?;
        enc.finish()?;
    }
    let encryptor = age::Encryptor::with_user_passphrase(age::secrecy::SecretString::new(passphrase.to_string()));
    let mut out_bytes = Vec::new();
    {
        let mut w = encryptor.wrap_output(&mut out_bytes)
            .map_err(|e| AppError::new("E_SYNC", format!("Ошибка шифрования: {e}")))?;
        w.write_all(&gz)?;
        w.finish().map_err(|e| AppError::new("E_SYNC", format!("Ошибка шифрования: {e}")))?;
    }

    std::fs::create_dir_all(out_dir)?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let file_name = format!("msp-sync-{}-{}.msp-sync", &node_id[..8.min(node_id.len())], stamp);
    let path: PathBuf = out_dir.join(&file_name);
    std::fs::write(&path, &out_bytes)?;
    let sha256 = hex_sha256(&out_bytes);

    Ok(SyncExport {
        file_name,
        path: path.to_string_lossy().to_string(),
        sha256,
        node_id,
        counts,
        conflicts: Vec::new(),
    })
}

fn collect_orgs(db: &Db, scope: Option<&[String]>) -> AppResult<Vec<Value>> {
    match scope {
        Some(ids) if !ids.is_empty() => {
            let all = table_rows(db, "organizations", None, None)?;
            Ok(all.into_iter().filter(|v| {
                v.get("id").and_then(|x| x.as_str()).map(|id| ids.iter().any(|s| s == id)).unwrap_or(false)
            }).collect())
        }
        _ => table_rows(db, "organizations", None, None),
    }
}

fn collect_by_org(db: &Db, table: &str, scope: Option<&[String]>) -> AppResult<Vec<Value>> {
    match scope {
        Some(ids) if !ids.is_empty() => {
            let all = table_rows(db, table, None, None)?;
            Ok(all.into_iter().filter(|v| {
                v.get("organization_id").and_then(|x| x.as_str()).map(|id| ids.iter().any(|s| s == id)).unwrap_or(false)
            }).collect())
        }
        _ => table_rows(db, table, None, None),
    }
}

#[derive(Debug)]
pub struct SyncPackage {
    pub manifest: Value,
    pub rows: Vec<(String, Value)>,
}

pub fn read_package(path: &Path, passphrase: &str) -> AppResult<SyncPackage> {
    let encrypted = std::fs::read(path)?;
    let decryptor = match age::Decryptor::new(&encrypted[..])
        .map_err(|e| AppError::new("E_SYNC", format!("Не удалось прочитать пакет: {e}")))? {
        age::Decryptor::Passphrase(d) => d,
        _ => return Err(AppError::new("E_SYNC", "Пакет зашифрован не парольной фразой")),
    };
    let mut decrypted = Vec::new();
    let mut reader = decryptor
        .decrypt(&age::secrecy::SecretString::new(passphrase.to_string()), None)
        .map_err(|e| AppError::new("E_SYNC", format!("Неверная парольная фраза или повреждённый пакет: {e}")))?;
    reader.read_to_end(&mut decrypted).map_err(|e| AppError::new("E_SYNC", format!("Ошибка расшифровки: {e}")))?;
    let mut gz = GzDecoder::new(&decrypted[..]);
    let mut text = String::new();
    gz.read_to_string(&mut text)?;
    let mut iter = text.lines();
    let manifest: Value = match iter.next() {
        Some(l) => serde_json::from_str(l)?,
        None => return Err(AppError::new("E_SYNC", "Пакет пуст")),
    };
    if manifest.get("format").and_then(|v| v.as_str()) != Some("msp-sync") {
        return Err(AppError::new("E_SYNC", "Это не пакет msp-sync"));
    }
    let mut rows = Vec::new();
    for line in iter {
        if line.trim().is_empty() { continue; }
        let v: Value = serde_json::from_str(line)?;
        let t = v.get("t").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let r = v.get("r").cloned().unwrap_or(Value::Null);
        if !SYNC_TABLES.contains(&t.as_str()) {
            return Err(AppError::new("E_SYNC", format!("Неизвестная таблица в пакете: {t}")));
        }
        rows.push((t, r));
    }
    Ok(SyncPackage { manifest, rows })
}
