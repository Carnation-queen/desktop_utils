//! SQLite 存储层：所有配置、节假日、小说正文、审计日志都落在同一个库里。
//!
//! 数据库位置：`~/.desktop_utils/desktop_utils.db`（WAL 模式）。

use anyhow::{Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const SCHEMA_VERSION: i64 = 1;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
    #[allow(dead_code)]
    path: Option<PathBuf>,
}

impl Db {
    pub fn open_default() -> Result<Self> {
        Self::open(data_dir()?.join("desktop_utils.db"))
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("无法创建数据目录 {}", dir.display()))?;
        }
        let conn = Connection::open(&path)
            .with_context(|| format!("无法打开数据库 {}", path.display()))?;
        Self::init(conn, Some(path))
    }

    /// 测试用：内存库。
    #[allow(dead_code)]
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, None)
    }

    fn init(conn: Connection, path: Option<PathBuf>) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path,
        };
        db.migrate()?;
        Ok(db)
    }

    #[allow(dead_code)]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 在锁内拿到连接执行一组操作。
    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self.conn.lock().expect("db mutex poisoned");
        f(&guard)
    }

    fn migrate(&self) -> Result<()> {
        self.with(|c| {
            c.execute_batch(
                r#"
                CREATE TABLE IF NOT EXISTS meta (
                    key   TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS app_settings (
                    id                INTEGER PRIMARY KEY CHECK (id = 1),
                    auto_start        INTEGER NOT NULL DEFAULT 0,
                    auto_update_check INTEGER NOT NULL DEFAULT 1,
                    update_source     TEXT    NOT NULL DEFAULT 'Carnation-queen/desktop_utils',
                    language          TEXT    NOT NULL DEFAULT 'system',
                    ui_font_size      REAL    NOT NULL DEFAULT 15.0,
                    shutdown_dry_run  INTEGER NOT NULL DEFAULT 1
                );

                CREATE TABLE IF NOT EXISTS shutdown_config (
                    id              INTEGER PRIMARY KEY CHECK (id = 1),
                    mode            TEXT    NOT NULL DEFAULT 'off',
                    once_at_ms      INTEGER,
                    time_hhmm       TEXT    NOT NULL DEFAULT '18:00',
                    last_fired_date TEXT
                );

                CREATE TABLE IF NOT EXISTS holidays (
                    date          TEXT PRIMARY KEY,          -- YYYY-MM-DD
                    year          INTEGER NOT NULL,
                    kind          TEXT NOT NULL DEFAULT 'holiday', -- holiday | workday
                    note          TEXT,
                    imported_at_ms INTEGER NOT NULL
                );

                CREATE TABLE IF NOT EXISTS audit_log (
                    id       INTEGER PRIMARY KEY AUTOINCREMENT,
                    ts_ms    INTEGER NOT NULL,
                    local_ts TEXT    NOT NULL,
                    level    TEXT    NOT NULL,
                    event    TEXT    NOT NULL,
                    detail   TEXT
                );
                CREATE INDEX IF NOT EXISTS idx_audit_ts ON audit_log(ts_ms);

                CREATE TABLE IF NOT EXISTS novels (
                    id            INTEGER PRIMARY KEY AUTOINCREMENT,
                    title         TEXT    NOT NULL,
                    content       TEXT    NOT NULL,          -- 统一转成 UTF-8 存库
                    encoding      TEXT    NOT NULL,          -- 原始编码名，仅作记录
                    char_count    INTEGER NOT NULL,
                    imported_at_ms INTEGER NOT NULL,
                    last_read_ms  INTEGER,
                    char_offset   INTEGER NOT NULL DEFAULT 0 -- 阅读进度（字符偏移）
                );

                CREATE TABLE IF NOT EXISTS novel_chapters (
                    id          INTEGER PRIMARY KEY AUTOINCREMENT,
                    novel_id    INTEGER NOT NULL REFERENCES novels(id) ON DELETE CASCADE,
                    ordinal     INTEGER NOT NULL,
                    title       TEXT    NOT NULL,
                    char_offset INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_chapter_novel ON novel_chapters(novel_id, ordinal);

                CREATE TABLE IF NOT EXISTS i18n (
                    locale TEXT NOT NULL,
                    key    TEXT NOT NULL,
                    value  TEXT NOT NULL,
                    PRIMARY KEY (locale, key)
                );
                "#,
            )?;

            // 单行表默认值
            c.execute(
                "INSERT OR IGNORE INTO app_settings (id) VALUES (1)",
                [],
            )?;
            c.execute(
                "INSERT OR IGNORE INTO shutdown_config (id) VALUES (1)",
                [],
            )?;
            Ok(())
        })?;

        super::i18n::seed(self)?;
        self.set_meta("schema_version", &SCHEMA_VERSION.to_string())?;
        Ok(())
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
            Ok(())
        })
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        self.with(|c| {
            Ok(c.query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
                r.get::<_, String>(0)
            })
            .optional()?)
        })
    }
}

/// `~/.desktop_utils`，可用 `DESKTOP_UTILS_HOME` 覆盖（测试/便携用）。
pub fn data_dir() -> Result<PathBuf> {
    if let Ok(custom) = std::env::var("DESKTOP_UTILS_HOME")
        && !custom.trim().is_empty()
    {
        return Ok(PathBuf::from(custom));
    }
    let home = dirs::home_dir().context("找不到用户主目录")?;
    Ok(home.join(".desktop_utils"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_names(db: &Db) -> Vec<String> {
        db.with(|c| {
            let mut stmt = c.prepare(
                "SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
        .unwrap()
    }

    #[test]
    fn creates_all_tables_and_seeds_i18n() {
        let db = Db::open_in_memory().unwrap();
        let names = table_names(&db);
        for expected in [
            "app_settings",
            "audit_log",
            "holidays",
            "i18n",
            "meta",
            "novel_chapters",
            "novels",
            "shutdown_config",
        ] {
            assert!(names.contains(&expected.to_string()), "缺表: {expected}");
        }
        let i18n_count: i64 = db
            .with(|c| Ok(c.query_row("SELECT COUNT(*) FROM i18n", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(
            i18n_count as usize,
            crate::i18n::MESSAGES.len() * 2,
            "中英两套文案都要入库"
        );
        assert_eq!(db.get_meta("schema_version").unwrap().as_deref(), Some("1"));
        // 单行表默认值已就绪
        let settings = crate::service::settings::load_settings(&db).unwrap();
        assert!(settings.shutdown_dry_run);
        assert_eq!(
            crate::service::settings::load_shutdown(&db).unwrap().mode,
            crate::model::ShutdownMode::Off
        );
    }

    #[test]
    fn persists_to_file_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("desktop_utils.db");
        {
            let db = Db::open(&path).unwrap();
            db.set_meta("k", "v").unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.get_meta("k").unwrap().as_deref(), Some("v"));
        assert!(path.exists());
    }
}

