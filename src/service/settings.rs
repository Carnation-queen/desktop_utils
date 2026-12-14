//! 应用设置（`app_settings` 单行表）。

use crate::db::Db;
use crate::model::{AppSettings, Lang, ShutdownConfig, ShutdownMode};
use anyhow::Result;
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use rusqlite::{params, OptionalExtension};

pub fn load_settings(db: &Db) -> Result<AppSettings> {
    db.with(|c| {
        let row = c
            .query_row(
                "SELECT auto_start, auto_update_check, update_source, language,
                        ui_font_size, shutdown_dry_run
                 FROM app_settings WHERE id = 1",
                [],
                |r| {
                    Ok(AppSettings {
                        auto_start: r.get::<_, i64>(0)? != 0,
                        auto_update_check: r.get::<_, i64>(1)? != 0,
                        update_source: r.get::<_, String>(2)?,
                        language: Lang::parse(&r.get::<_, String>(3)?),
                        ui_font_size: r.get::<_, f64>(4)? as f32,
                        shutdown_dry_run: r.get::<_, i64>(5)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    })
}

pub fn save_settings(db: &Db, s: &AppSettings) -> Result<()> {
    db.with(|c| {
        c.execute(
            "UPDATE app_settings SET auto_start = ?1, auto_update_check = ?2,
                    update_source = ?3, language = ?4, ui_font_size = ?5,
                    shutdown_dry_run = ?6
             WHERE id = 1",
            params![
                s.auto_start as i64,
                s.auto_update_check as i64,
                s.update_source.trim(),
                s.language.as_str(),
                s.ui_font_size as f64,
                s.shutdown_dry_run as i64,
            ],
        )?;
        Ok(())
    })
}

pub fn load_shutdown(db: &Db) -> Result<ShutdownConfig> {
    db.with(|c| {
        let row = c
            .query_row(
                "SELECT mode, once_at_ms, time_hhmm, last_fired_date
                 FROM shutdown_config WHERE id = 1",
                [],
                |r| {
                    let once_ms: Option<i64> = r.get(1)?;
                    let last: Option<String> = r.get(3)?;
                    Ok(ShutdownConfig {
                        mode: ShutdownMode::parse(&r.get::<_, String>(0)?),
                        once_at: once_ms.and_then(|ms| Local.timestamp_millis_opt(ms).single()),
                        time_hhmm: r.get::<_, String>(2)?,
                        last_fired_date: last.and_then(|d| NaiveDate::parse_from_str(&d, "%Y-%m-%d").ok()),
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    })
}

pub fn save_shutdown(db: &Db, cfg: &ShutdownConfig) -> Result<()> {
    db.with(|c| {
        c.execute(
            "UPDATE shutdown_config SET mode = ?1, once_at_ms = ?2, time_hhmm = ?3,
                    last_fired_date = ?4
             WHERE id = 1",
            params![
                cfg.mode.as_str(),
                cfg.once_at.as_ref().map(|d| d.timestamp_millis()),
                cfg.time_hhmm.trim(),
                cfg.last_fired_date.map(|d| d.format("%Y-%m-%d").to_string()),
            ],
        )?;
        Ok(())
    })
}

/// 记录一次触发日期（用于防重复）。
pub fn mark_fired(db: &Db, date: NaiveDate) -> Result<()> {
    db.with(|c| {
        c.execute(
            "UPDATE shutdown_config SET last_fired_date = ?1 WHERE id = 1",
            params![date.format("%Y-%m-%d").to_string()],
        )?;
        Ok(())
    })
}

/// 只在审计日志里追加一条人类可读的配置快照。
pub fn describe(cfg: &ShutdownConfig) -> String {
    let once = cfg
        .once_at
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "-".to_string());
    format!(
        "mode={} time={} once_at={} last_fired={}",
        cfg.mode,
        cfg.time_hhmm,
        once,
        cfg.last_fired_date
            .map(|d| d.to_string())
            .unwrap_or_else(|| "-".to_string())
    )
}

pub fn now_ms() -> i64 {
    Local::now().timestamp_millis()
}

pub fn fmt_ms(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => ms.to_string(),
    }
}

pub fn fmt_ms_full(ms: i64) -> String {
    match Local.timestamp_millis_opt(ms).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M:%S%.3f").to_string(),
        None => ms.to_string(),
    }
}

#[allow(dead_code)]
pub fn to_local(ms: i64) -> Option<DateTime<Local>> {
    Local.timestamp_millis_opt(ms).single()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let mut s = load_settings(&db).unwrap();
        assert!(s.shutdown_dry_run, "演练模式默认开启");
        s.auto_start = true;
        s.language = Lang::En;
        s.ui_font_size = 18.0;
        s.shutdown_dry_run = false;
        save_settings(&db, &s).unwrap();
        assert_eq!(load_settings(&db).unwrap(), s);
    }

    #[test]
    fn shutdown_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let mut cfg = load_shutdown(&db).unwrap();
        assert_eq!(cfg.mode, ShutdownMode::Off);
        cfg.mode = ShutdownMode::Workday;
        cfg.time_hhmm = "19:30".into();
        cfg.once_at = Some(Local.with_ymd_and_hms(2026, 12, 31, 23, 0, 0).unwrap());
        save_shutdown(&db, &cfg).unwrap();
        let back = load_shutdown(&db).unwrap();
        assert_eq!(back.mode, ShutdownMode::Workday);
        assert_eq!(back.time_hhmm, "19:30");
        assert!(back.once_at.is_some());
    }
}
