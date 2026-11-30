use std::path::{Path, PathBuf};

use chrono::{SecondsFormat, Utc};
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::Connection;
use rusqlite_migration::{Migrations, M};

use crate::error::{AppError, AppResult};

pub const CURRENT_SCHEMA_VERSION: i64 = 3;

/// RFC3339 UTC with milliseconds, e.g. `2026-09-01T10:00:00.000Z`.
pub fn now_utc() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

#[derive(Clone)]
pub struct Db {
    pub pool: Pool<SqliteConnectionManager>,
    pub data_dir: PathBuf,
}

fn apply_pragmas(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA foreign_keys=ON;
         PRAGMA busy_timeout=5000;
         PRAGMA synchronous=NORMAL;",
    )
}

impl Db {
    /// Open (creating if needed) the database at `data_dir/msp-ecp.sqlite3`,
    /// creating the standard subdirectories. Migrations run in a transaction;
    /// when the existing schema is older than `CURRENT_SCHEMA_VERSION` a
    /// `pre-migration-<ts>.sqlite3` backup is written first.
    pub fn open(data_dir: impl AsRef<Path>) -> AppResult<Self> {
        let data_dir = data_dir.as_ref().to_path_buf();
        for sub in ["backups", "logs", "protocols", "exports"] {
            std::fs::create_dir_all(data_dir.join(sub))?;
        }
        let db_path = data_dir.join("msp-ecp.sqlite3");
        let manager = SqliteConnectionManager::file(&db_path).with_init(|c| apply_pragmas(c));
        let pool = Pool::builder().max_size(4).build(manager)?;
        let mut conn = pool.get()?;
        Self::migrate(&mut conn, &db_path)?;
        drop(conn);
        Ok(Self { pool, data_dir })
    }

    /// In-memory database (tests). One connection only so the schema persists.
    pub fn open_memory() -> AppResult<Self> {
        let manager = SqliteConnectionManager::memory().with_init(|c| {
            c.execute_batch("PRAGMA foreign_keys=ON;")?;
            Ok(())
        });
        let pool = Pool::builder().max_size(1).build(manager)?;
        let mut conn = pool.get()?;
        let migrations = Self::migrations();
        migrations
            .to_latest(&mut conn)
            .map_err(|e| AppError::new("E_MIGRATION", format!("Ошибка миграции: {e}")))?;
        conn.execute(
            "INSERT INTO settings(key,value) VALUES('schema_version',?1)",
            [CURRENT_SCHEMA_VERSION.to_string()],
        )?;
        drop(conn);
        Ok(Self { pool, data_dir: std::env::temp_dir() })
    }

    fn migrations() -> Migrations<'static> {
        Migrations::new(vec![
            M::up(include_str!("../../migrations/001_init.sql")),
            M::up(include_str!("../../migrations/002_historical.sql")),
            M::up(include_str!("../../migrations/003_hist_source_file.sql")),
        ])
    }

    fn migrate(conn: &mut Connection, db_path: &Path) -> AppResult<()> {
        let migrations = Self::migrations();
        let has_schema: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='settings'",
            [],
            |r| r.get(0),
        )?;
        let stored: Option<String> = if has_schema == 1 {
            conn.query_row("SELECT value FROM settings WHERE key='schema_version'", [], |r| r.get(0)).ok()
        } else {
            None
        };
        let stored_version: i64 = stored.and_then(|s| s.parse().ok()).unwrap_or(0);
        if has_schema == 1 && stored_version < CURRENT_SCHEMA_VERSION {
            let stamp = Utc::now().format("%Y%m%d-%H%M%S");
            let backup = db_path.with_file_name(format!("pre-migration-{stamp}.sqlite3"));
            if let Some(parent) = backup.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = conn.execute("VACUUM INTO ?1", [backup.to_string_lossy().to_string()]);
        }
        migrations
            .to_latest(conn)
            .map_err(|e| AppError::new("E_MIGRATION", format!("Ошибка миграции: {e}")))?;
        conn.execute(
            "INSERT INTO settings(key,value) VALUES('schema_version',?1)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [CURRENT_SCHEMA_VERSION.to_string()],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.pool.get()?;
        let r = conn
            .query_row("SELECT value FROM settings WHERE key=?1", [key], |row| row.get::<_, String>(0))
            .ok();
        Ok(r)
    }

    pub fn get_setting_or(&self, key: &str, default: &str) -> AppResult<String> {
        Ok(self.get_setting(key)?.unwrap_or_else(|| default.to_string()))
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.pool.get()?;
        conn.execute(
            "INSERT INTO settings(key,value) VALUES(?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Local node identity (UUIDv7). Created on first run.
    pub fn node_id(&self) -> AppResult<String> {
        if let Some(v) = self.get_setting("node_id")? {
            return Ok(v);
        }
        let id = uuid::Uuid::now_v7().to_string();
        self.set_setting("node_id", &id)?;
        Ok(id)
    }

    pub fn node_role(&self) -> AppResult<String> {
        self.get_setting_or("node_role", "central")
    }

    pub fn is_central(&self) -> AppResult<bool> {
        Ok(self.node_role()? == "central")
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("msp-ecp.sqlite3")
    }

    /// `VACUUM INTO` a timestamped backup; returns the created path.
    pub fn backup_now(&self, prefix: &str) -> AppResult<PathBuf> {
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let dir = self.data_dir.join("backups");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{prefix}-{stamp}.sqlite3"));
        let conn = self.pool.get()?;
        conn.execute("VACUUM INTO ?1", [path.to_string_lossy().to_string()])
            .map_err(|e| AppError::new("E_BACKUP", format!("Не удалось создать резервную копию: {e}")))?;
        Ok(path)
    }

    pub fn audit(&self, kind: &str, entity_type: Option<&str>, entity_id: Option<&str>, message: &str) -> AppResult<()> {
        let conn = self.pool.get()?;
        conn.execute(
            "INSERT INTO audit_log(id,at,kind,entity_type,entity_id,message) VALUES(?1,?2,?3,?4,?5,?6)",
            rusqlite::params![uuid::Uuid::new_v4().to_string(), now_utc(), kind, entity_type, entity_id, message],
        )?;
        Ok(())
    }
}

/// Trim and map empty string to `None` for optional TEXT columns.
pub fn opt(v: Option<&str>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
