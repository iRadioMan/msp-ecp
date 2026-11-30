use rusqlite::Row;

use crate::error::{AppError, AppResult};

/// Role guard: satellite nodes may not mutate shared reference/dictionary data
/// or create facts / run exports. Central may do everything.
pub fn require_central(db: &crate::db::Db) -> AppResult<()> {
    if db.is_central()? {
        Ok(())
    } else {
        Err(AppError::forbidden(
            "Операция доступна только на центральном узле",
        ))
    }
}

pub fn get_opt_i64(row: &Row, idx: usize) -> rusqlite::Result<Option<i64>> {
    row.get::<_, Option<i64>>(idx)
}

pub fn get_bool(row: &Row, idx: usize) -> rusqlite::Result<bool> {
    Ok(row.get::<_, i64>(idx)? != 0)
}

pub fn normalize_opt(v: &Option<String>) -> Option<String> {
    v.as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
