//! 关机审计日志：全部写进 SQLite 的 `audit_log` 表，自动保留 30 天。

use crate::db::Db;
use crate::model::AuditEntry;
use crate::service::settings::{fmt_ms_full, now_ms};
use anyhow::Result;
use rusqlite::params;

pub const RETENTION_DAYS: i64 = 30;

/// 事件名常量，防止各处拼错。
pub mod event {
    pub const STARTUP: &str = "app_start";
    pub const EXIT: &str = "app_exit";
    pub const SCHED_START: &str = "scheduler_start";
    pub const CONFIG_SET: &str = "config_set";
    pub const CONFIG_CANCEL: &str = "config_cancel";
    pub const FIRED: &str = "shutdown_fired";
    pub const DRY_RUN: &str = "shutdown_dry_run";
    pub const FIRED_FAILED: &str = "shutdown_failed";
    pub const ONCE_MISSED: &str = "once_missed";
    pub const HOLIDAY_IMPORT: &str = "holiday_import";
    pub const NOVEL_IMPORT: &str = "novel_import";
    pub const UPDATE_CHECK: &str = "update_check";
    pub const UPDATE_DOWNLOAD: &str = "update_download";
}

pub fn log(db: &Db, level: &str, event: &str, detail: impl Into<Option<String>>) -> Result<()> {
    let ms = now_ms();
    let detail = detail.into();
    db.with(|c| {
        c.execute(
            "INSERT INTO audit_log (ts_ms, local_ts, level, event, detail)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![ms, fmt_ms_full(ms), level, event, detail],
        )?;
        Ok(())
    })
}

pub fn info(db: &Db, event: &str, detail: impl Into<Option<String>>) -> Result<()> {
    log(db, "INFO", event, detail)
}

pub fn warn(db: &Db, event: &str, detail: impl Into<Option<String>>) -> Result<()> {
    log(db, "WARN", event, detail)
}

pub fn error(db: &Db, event: &str, detail: impl Into<Option<String>>) -> Result<()> {
    log(db, "ERROR", event, detail)
}

/// 保留最近 30 天。
pub fn prune(db: &Db) -> Result<usize> {
    let cutoff = now_ms() - RETENTION_DAYS * 24 * 3600 * 1000;
    db.with(|c| Ok(c.execute("DELETE FROM audit_log WHERE ts_ms < ?1", params![cutoff])?))
}

pub fn list(db: &Db, limit: usize) -> Result<Vec<AuditEntry>> {
    db.with(|c| {
        let mut stmt = c.prepare(
            "SELECT ts_ms, local_ts, level, event, detail
             FROM audit_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(AuditEntry {
                ts_ms: r.get(0)?,
                local_ts: r.get(1)?,
                level: r.get(2)?,
                event: r.get(3)?,
                detail: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    })
}

#[allow(dead_code)]
pub fn count(db: &Db) -> Result<i64> {
    db.with(|c| Ok(c.query_row("SELECT COUNT(*) FROM audit_log", [], |r| r.get(0))?))
}

pub fn clear(db: &Db) -> Result<()> {
    db.with(|c| {
        c.execute("DELETE FROM audit_log", [])?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_and_read_back_newest_first() {
        let db = Db::open_in_memory().unwrap();
        info(&db, event::STARTUP, Some("v1.0.5".to_string())).unwrap();
        warn(&db, event::ONCE_MISSED, None).unwrap();
        let rows = list(&db, 10).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].event, event::ONCE_MISSED);
        assert_eq!(rows[1].level, "INFO");
        assert!(rows[1].local_ts.contains('.'), "毫秒精度时间戳");
        assert_eq!(count(&db).unwrap(), 2);
        clear(&db).unwrap();
        assert_eq!(count(&db).unwrap(), 0);
    }
}
