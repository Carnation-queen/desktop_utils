//! 调度器：每 1 秒 tick 一次，判断"现在该不该关机"。
//!
//! 判断逻辑抽成纯函数 [`decide_fire`]，方便单元测试；线程只负责循环 + 落库 + 执行。
//!
//! 两个刻意的设计：
//! 1. **宽限窗口 90 秒**：只在触发时刻之后 90 秒内允许开机，避免程序晚启动
//!    几个小时后突然关机（原 Java 版没有这个保护）。
//! 2. **同一天只触发一次**：用 `last_fired_date` 兜底，防止 tick 重复执行。

use crate::db::Db;
use crate::model::{HolidayKind, ShutdownConfig, ShutdownMode};
use crate::service::{audit, holiday, settings, shutdown};
use anyhow::Result;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Weekday};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration as StdDuration;

/// 触发时刻之后仍允许关机的宽限窗口。
pub const GRACE_SECS: i64 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FireReason {
    Once,
    Daily,
    Workday,
}

impl FireReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Once => "once",
            Self::Daily => "daily",
            Self::Workday => "workday",
        }
    }
}

/// 某个日期在 Workday 模式下来算不算上班日。
pub fn is_workday(date: NaiveDate, holidays: &HashMap<NaiveDate, HolidayKind>) -> bool {
    match holidays.get(&date) {
        Some(HolidayKind::Workday) => true,   // 调休上班日，即使是周末也算
        Some(HolidayKind::Holiday) => false,  // 节假日，跳过
        None => !matches!(date.weekday(), Weekday::Sat | Weekday::Sun),
    }
}

/// 核心判断：返回 `Some(reason)` 表示此刻应当关机。
pub fn decide_fire(
    now: DateTime<Local>,
    cfg: &ShutdownConfig,
    holidays: &HashMap<NaiveDate, HolidayKind>,
) -> Option<FireReason> {
    let today = now.date_naive();

    match cfg.mode {
        ShutdownMode::Off => None,
        ShutdownMode::Once => {
            let at = cfg.once_at?;
            if cfg.last_fired_date == Some(at.date_naive()) {
                return None;
            }
            if now >= at && now <= at + Duration::seconds(GRACE_SECS) {
                Some(FireReason::Once)
            } else {
                None
            }
        }
        ShutdownMode::Daily | ShutdownMode::Workday => {
            if cfg.last_fired_date == Some(today) {
                return None;
            }
            if cfg.mode == ShutdownMode::Workday && !is_workday(today, holidays) {
                return None;
            }
            let at = today.and_time(cfg.trigger_time());
            let at = Local.from_local_datetime(&at).single()?;
            if now >= at && now <= at + Duration::seconds(GRACE_SECS) {
                Some(if cfg.mode == ShutdownMode::Daily {
                    FireReason::Daily
                } else {
                    FireReason::Workday
                })
            } else {
                None
            }
        }
    }
}

/// 下一次触发时刻（UI 展示用）。找不到返回 None。
pub fn next_run(
    now: DateTime<Local>,
    cfg: &ShutdownConfig,
    holidays: &HashMap<NaiveDate, HolidayKind>,
) -> Option<DateTime<Local>> {
    match cfg.mode {
        ShutdownMode::Off => None,
        ShutdownMode::Once => cfg.once_at.filter(|at| *at > now),
        ShutdownMode::Daily | ShutdownMode::Workday => {
            for offset in 0..=400i64 {
                let date = now.date_naive() + Duration::days(offset);
                if cfg.mode == ShutdownMode::Workday && !is_workday(date, holidays) {
                    continue;
                }
                let naive = date.and_time(cfg.trigger_time());
                let Some(at) = Local.from_local_datetime(&naive).single() else {
                    continue;
                };
                if at > now {
                    return Some(at);
                }
            }
            None
        }
    }
}

/// 单次模式如果错过了（程序那时候没在跑），自动取消并记审计 —— 避免下次开机就被关。
pub fn cancel_missed_once(db: &Db, cfg: &mut ShutdownConfig) -> Result<bool> {
    if cfg.mode != ShutdownMode::Once {
        return Ok(false);
    }
    let now = Local::now();
    let Some(at) = cfg.once_at else {
        return Ok(false);
    };
    if now > at + Duration::seconds(GRACE_SECS) {
        let detail = format!("错过的一次性关机任务已自动取消（原定 {}）", at.format("%Y-%m-%d %H:%M:%S"));
        cfg.mode = ShutdownMode::Off;
        cfg.once_at = None;
        settings::save_shutdown(db, cfg)?;
        audit::warn(db, audit::event::ONCE_MISSED, Some(detail))?;
        return Ok(true);
    }
    Ok(false)
}

#[derive(Debug, Clone, Default)]
pub struct SchedulerStatus {
    pub armed: bool,
    pub dry_run: bool,
    pub next_run_ms: Option<i64>,
    pub next_run_local: String,
    pub last_check_ms: i64,
    pub last_fired_ms: Option<i64>,
}

pub struct Scheduler {
    status: Arc<Mutex<SchedulerStatus>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Scheduler {
    pub fn start(db: Db) -> Self {
        let status = Arc::new(Mutex::new(SchedulerStatus::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let status_thread = Arc::clone(&status);
        let stop_thread = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            let _ = audit::info(&db, audit::event::SCHED_START, Some(shutdown::plan().to_string()));
            while !stop_thread.load(Ordering::Relaxed) {
                if let Err(e) = tick(&db, &status_thread) {
                    let _ = audit::error(&db, "scheduler_tick_failed", Some(e.to_string()));
                }
                thread::sleep(StdDuration::from_secs(1));
            }
        });
        Self {
            status,
            stop,
            handle: Some(handle),
        }
    }

    pub fn status(&self) -> SchedulerStatus {
        self.status.lock().expect("status poisoned").clone()
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn tick(db: &Db, status: &Arc<Mutex<SchedulerStatus>>) -> Result<()> {
    let mut cfg = settings::load_shutdown(db)?;
    let app = settings::load_settings(db)?;
    let holidays = holiday::kind_map(db)?;
    let now = Local::now();

    // 每天只做一次的一次性任务清理
    if cancel_missed_once(db, &mut cfg)? {
        // cfg 已被改写，继续用新的（mode = Off）
    }

    let next = next_run(now, &cfg, &holidays);
    {
        let mut s = status.lock().expect("status poisoned");
        s.armed = cfg.mode != ShutdownMode::Off;
        s.dry_run = app.shutdown_dry_run;
        s.next_run_ms = next.map(|d| d.timestamp_millis());
        s.next_run_local = next
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default();
        s.last_check_ms = now.timestamp_millis();
    }

    if let Some(reason) = decide_fire(now, &cfg, &holidays) {
        let detail = format!(
            "mode={} 计划触发={} 实际触发={}(epoch_ms={}) dry_run={}",
            reason.as_str(),
            next.map(|d| d.format("%Y-%m-%d %H:%M:%S%.3f").to_string())
                .unwrap_or_else(|| "-".into()),
            now.format("%Y-%m-%d %H:%M:%S%.3f"),
            now.timestamp_millis(),
            app.shutdown_dry_run,
        );

        if app.shutdown_dry_run {
            audit::info(db, audit::event::DRY_RUN, Some(detail))?;
        } else {
            match shutdown::perform() {
                Ok(()) => audit::info(db, audit::event::FIRED, Some(detail))?,
                Err(e) => audit::error(db, audit::event::FIRED_FAILED, Some(format!("{detail} err={e}")))?,
            }
        }
        settings::mark_fired(db, now.date_naive())?;

        // 一次性任务触发后自动回到 Off
        if reason == FireReason::Once {
            let mut done = settings::load_shutdown(db)?;
            done.mode = ShutdownMode::Off;
            done.once_at = None;
            settings::save_shutdown(db, &done)?;
        }

        if let Ok(mut s) = status.lock() {
            s.last_fired_ms = Some(now.timestamp_millis());
        }
        // 触发后 sleep 一点点，防止同一秒内重复进入（有 last_fired_date 兜底，这里是双保险）
        thread::sleep(StdDuration::from_millis(1100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveTime, TimeZone};

    fn at(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(y, m, d, hh, mm, ss)
            .single()
            .expect("valid local dt")
    }

    fn cfg(mode: ShutdownMode, time: &str) -> ShutdownConfig {
        ShutdownConfig {
            mode,
            once_at: None,
            time_hhmm: time.to_string(),
            last_fired_date: None,
        }
    }

    fn hol(pairs: &[(NaiveDate, HolidayKind)]) -> HashMap<NaiveDate, HolidayKind> {
        pairs.iter().copied().collect()
    }

    #[test]
    fn off_never_fires() {
        let c = cfg(ShutdownMode::Off, "18:00");
        assert_eq!(decide_fire(at(2026, 12, 14, 18, 0, 0), &c, &hol(&[])), None);
    }

    #[test]
    fn daily_fires_within_grace() {
        let c = cfg(ShutdownMode::Daily, "18:00");
        // 2026-12-14 是周一
        assert_eq!(
            decide_fire(at(2026, 12, 14, 18, 0, 30), &c, &hol(&[])),
            Some(FireReason::Daily)
        );
    }

    #[test]
    fn daily_does_not_fire_outside_grace() {
        let c = cfg(ShutdownMode::Daily, "18:00");
        assert_eq!(decide_fire(at(2026, 12, 14, 18, 5, 0), &c, &hol(&[])), None);
        assert_eq!(decide_fire(at(2026, 12, 14, 17, 59, 59), &c, &hol(&[])), None);
    }

    #[test]
    fn daily_does_not_repeat_same_day() {
        let mut c = cfg(ShutdownMode::Daily, "18:00");
        c.last_fired_date = Some(NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
        assert_eq!(decide_fire(at(2026, 12, 14, 18, 0, 10), &c, &hol(&[])), None);
    }

    #[test]
    fn workday_skips_weekend_and_holiday() {
        let c = cfg(ShutdownMode::Workday, "18:00");
        // 2026-12-19 周六
        assert_eq!(decide_fire(at(2026, 12, 19, 18, 0, 10), &c, &hol(&[])), None);
        // 2026-12-14 周一，但被标成放假日
        let d = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(
            decide_fire(at(2026, 12, 14, 18, 0, 10), &c, &hol(&[(d, HolidayKind::Holiday)])),
            None
        );
        // 同一个周一，没有例外 → 触发
        assert_eq!(
            decide_fire(at(2026, 12, 14, 18, 0, 10), &c, &hol(&[])),
            Some(FireReason::Workday)
        );
    }

    #[test]
    fn make_up_workday_overrides_weekend() {
        let c = cfg(ShutdownMode::Workday, "18:00");
        // 2026-12-19 周六，但标记为调休上班日
        let d = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        assert_eq!(
            decide_fire(at(2026, 12, 19, 18, 0, 10), &c, &hol(&[(d, HolidayKind::Workday)])),
            Some(FireReason::Workday)
        );
    }

    #[test]
    fn once_fires_once_only() {
        let mut c = cfg(ShutdownMode::Once, "18:00");
        c.once_at = Some(at(2026, 12, 14, 23, 0, 0));
        assert_eq!(decide_fire(at(2026, 12, 14, 23, 0, 5), &c, &hol(&[])), Some(FireReason::Once));
        c.last_fired_date = Some(NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
        assert_eq!(decide_fire(at(2026, 12, 14, 23, 0, 6), &c, &hol(&[])), None);
        // 错过后不再触发
        let mut late = cfg(ShutdownMode::Once, "18:00");
        late.once_at = Some(at(2026, 12, 14, 23, 0, 0));
        assert_eq!(decide_fire(at(2026, 12, 15, 9, 0, 0), &late, &hol(&[])), None);
    }

    #[test]
    fn next_run_skips_weekend_for_workday() {
        let c = cfg(ShutdownMode::Workday, "18:00");
        // 周五 19:00 → 下周一 18:00
        let n = next_run(at(2026, 12, 18, 19, 0, 0), &c, &hol(&[])).unwrap();
        assert_eq!(n.date_naive(), NaiveDate::from_ymd_opt(2026, 12, 21).unwrap());
        assert_eq!(n.time(), NaiveTime::from_hms_opt(18, 0, 0).unwrap());
    }

    #[test]
    fn next_run_today_if_before_trigger() {
        let c = cfg(ShutdownMode::Daily, "18:00");
        let n = next_run(at(2026, 12, 14, 9, 0, 0), &c, &hol(&[])).unwrap();
        assert_eq!(n, at(2026, 12, 14, 18, 0, 0));
    }

    #[test]
    fn missed_once_is_cancelled() {
        let db = Db::open_in_memory().unwrap();
        let mut c = cfg(ShutdownMode::Once, "18:00");
        c.once_at = Some(Local::now() - Duration::hours(5));
        settings::save_shutdown(&db, &c).unwrap();
        assert!(cancel_missed_once(&db, &mut c).unwrap());
        assert_eq!(c.mode, ShutdownMode::Off);
        assert_eq!(settings::load_shutdown(&db).unwrap().mode, ShutdownMode::Off);
        let logs = audit::list(&db, 5).unwrap();
        assert_eq!(logs[0].event, audit::event::ONCE_MISSED);
    }
}
