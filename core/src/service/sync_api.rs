use std::path::Path;

use crate::db::Db;
use crate::error::{AppError, AppResult};
use crate::sync::merge::{self, SyncApplyResult, SyncPreview};
use crate::sync::package::{self, SyncExport};

use super::settings_api::verify_passphrase;

fn check_pass(db: &Db, passphrase: &str) -> AppResult<()> {
    if passphrase.is_empty() {
        return Err(AppError::validation("Парольная фраза обмена обязательна"));
    }
    if db.get_setting("passphrase_verifier")?.map(|v| !v.is_empty()).unwrap_or(false)
        && !verify_passphrase(db, passphrase)?
    {
        return Err(AppError::new("E_SYNC_PASS", "Неверная парольная фраза обмена"));
    }
    Ok(())
}

pub fn sync_export(db: &Db, out_dir: &Path, passphrase: &str, scope_org_ids: &[String]) -> AppResult<SyncExport> {
    check_pass(db, passphrase)?;
    package::export(db, out_dir, passphrase, scope_org_ids)
}

pub fn sync_preview(db: &Db, path: &Path, passphrase: &str) -> AppResult<SyncPreview> {
    let pkg = package::read_package(path, passphrase)?;
    merge::preview(db, &pkg)
}

pub fn sync_apply(db: &Db, path: &Path, passphrase: &str) -> AppResult<SyncApplyResult> {
    let pkg = package::read_package(path, passphrase)?;
    merge::apply(db, &pkg)
}
