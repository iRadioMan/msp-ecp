use std::collections::BTreeMap;

use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;

use crate::db::Db;
use crate::error::{AppError, AppResult};

pub fn get_settings(db: &Db) -> AppResult<BTreeMap<String, String>> {
    let conn = db.pool.get()?;
    let mut stmt = conn.prepare("SELECT key,value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut map = BTreeMap::new();
    for row in rows {
        let (k, v) = row?;
        map.insert(k, v);
    }
    Ok(map)
}

pub fn set_setting(db: &Db, key: &str, value: &str) -> AppResult<()> {
    db.set_setting(key, value)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub app_version: String,
    pub node_id: String,
    pub node_role: String,
    pub data_dir: String,
    pub db_path: String,
    pub schema_version: i64,
    pub provider_id: Option<String>,
    pub region_code: Option<String>,
    pub has_passphrase: bool,
    pub first_run: bool,
}

pub fn app_info(db: &Db) -> AppResult<AppInfo> {
    let settings = get_settings(db)?;
    Ok(AppInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        node_id: db.node_id()?,
        node_role: db.get_setting_or("node_role", "central")?,
        data_dir: db.data_dir.to_string_lossy().to_string(),
        db_path: db.db_path().to_string_lossy().to_string(),
        schema_version: crate::db::CURRENT_SCHEMA_VERSION,
        provider_id: settings.get("provider_id").cloned(),
        region_code: settings.get("region_code").cloned(),
        has_passphrase: settings.get("passphrase_verifier").map(|v| !v.is_empty()).unwrap_or(false),
        first_run: !settings.contains_key("node_role"),
    })
}

pub fn hash_passphrase(pass: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pass.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::internal(format!("Ошибка хеширования пароля: {e}")))
}

pub fn verify_passphrase_verifier(verifier: &str, pass: &str) -> bool {
    match PasswordHash::new(verifier) {
        Ok(parsed) => Argon2::default().verify_password(pass.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

pub fn verify_passphrase(db: &Db, pass: &str) -> AppResult<bool> {
    match db.get_setting("passphrase_verifier")? {
        Some(v) if !v.is_empty() => Ok(verify_passphrase_verifier(&v, pass)),
        _ => Ok(false),
    }
}

/// First-run setup: role, provider, region, optional passphrase.
pub fn setup(db: &Db, role: &str, provider_id: &str, region_code: &str, passphrase: Option<String>) -> AppResult<()> {
    if !matches!(role, "central" | "satellite") {
        return Err(AppError::validation("Роль узла: central или satellite"));
    }
    if role == "satellite" {
        let p = passphrase.as_deref().unwrap_or("");
        if p.is_empty() {
            return Err(AppError::validation("Для узла satellite парольная фраза обмена обязательна"));
        }
    }
    db.set_setting("node_role", role)?;
    db.set_setting("provider_id", provider_id.trim())?;
    db.set_setting("region_code", region_code.trim())?;
    if db.get_setting("csv_separator")?.is_none() {
        db.set_setting("csv_separator", ",")?;
    }
    if db.get_setting("csv_date_format")?.is_none() {
        db.set_setting("csv_date_format", "dd.MM.yyyy")?;
    }
    if db.get_setting("backup_keep")?.is_none() {
        db.set_setting("backup_keep", "30")?;
    }
    if db.get_setting("allow_export_with_warnings")?.is_none() {
        db.set_setting("allow_export_with_warnings", "true")?;
    }
    if db.get_setting("fact_date_rule")?.is_none() {
        db.set_setting("fact_date_rule", "last_day")?;
    }
    if let Some(p) = passphrase.filter(|p| !p.is_empty()) {
        db.set_setting("passphrase_verifier", &hash_passphrase(&p)?)?;
    }
    db.node_id()?;
    Ok(())
}
