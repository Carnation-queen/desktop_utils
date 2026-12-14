//! 数据模型（都从 SQLite 行映射而来，不额外引入 ORM）。

use anyhow::{bail, Result};
use chrono::{DateTime, Local, NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShutdownMode {
    Off,
    Once,
    Daily,
    Workday,
}

impl ShutdownMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Once => "once",
            Self::Daily => "daily",
            Self::Workday => "workday",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "once" => Self::Once,
            "daily" => Self::Daily,
            "workday" => Self::Workday,
            _ => Self::Off,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Off => "mode.off",
            Self::Once => "mode.once",
            Self::Daily => "mode.daily",
            Self::Workday => "mode.workday",
        }
    }
}

impl fmt::Display for ShutdownMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShutdownConfig {
    pub mode: ShutdownMode,
    /// 单次模式下的一次性时刻
    pub once_at: Option<DateTime<Local>>,
    /// `HH:MM`，Daily / Workday 使用
    pub time_hhmm: String,
    /// 上一次真正触发关机的本地日期，用于防止同一天重复触发
    pub last_fired_date: Option<NaiveDate>,
}

impl Default for ShutdownConfig {
    fn default() -> Self {
        Self {
            mode: ShutdownMode::Off,
            once_at: None,
            time_hhmm: "18:00".to_string(),
            last_fired_date: None,
        }
    }
}

impl ShutdownConfig {
    /// 解析 `HH:MM`；非法输入退化为 18:00。
    pub fn trigger_time(&self) -> NaiveTime {
        NaiveTime::parse_from_str(self.time_hhmm.trim(), "%H:%M")
            .unwrap_or_else(|_| NaiveTime::from_hms_opt(18, 0, 0).expect("18:00"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    System,
    Zh,
    En,
}

impl Lang {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Zh => "zh",
            Self::En => "en",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "zh" => Self::Zh,
            "en" => Self::En,
            _ => Self::System,
        }
    }

    /// 系统语言是中文就用中文，否则英文。
    pub fn resolved(self) -> ResolvedLang {
        match self {
            Self::Zh => ResolvedLang::Zh,
            Self::En => ResolvedLang::En,
            Self::System => {
                let env = std::env::var("LANG")
                    .or_else(|_| std::env::var("LC_ALL"))
                    .or_else(|_| std::env::var("LANGUAGE"))
                    .unwrap_or_default();
                let lower = env.to_lowercase();
                if lower.starts_with("zh") {
                    ResolvedLang::Zh
                } else if lower.is_empty() {
                    // 拿不到环境变量时按平台默认：中文区常见，仍偏保守取英文
                    ResolvedLang::En
                } else {
                    ResolvedLang::En
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedLang {
    Zh,
    En,
}

impl ResolvedLang {
    #[allow(dead_code)]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppSettings {
    pub auto_start: bool,
    pub auto_update_check: bool,
    /// `owner/repo`
    pub update_source: String,
    pub language: Lang,
    pub ui_font_size: f32,
    /// true 时只写审计日志、不真的执行关机（默认开启，防误伤）
    pub shutdown_dry_run: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_start: false,
            auto_update_check: true,
            update_source: "Carnation-queen/desktop_utils".to_string(),
            language: Lang::System,
            ui_font_size: 15.0,
            shutdown_dry_run: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HolidayKind {
    /// 放假日期，Workday 模式跳过
    Holiday,
    /// 调休上班日，即使落在周末也要关机
    Workday,
}

impl HolidayKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Holiday => "holiday",
            Self::Workday => "workday",
        }
    }

    pub fn parse(s: &str) -> Self {
        if s == "workday" {
            Self::Workday
        } else {
            Self::Holiday
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Holiday {
    pub date: NaiveDate,
    pub kind: HolidayKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub ts_ms: i64,
    pub local_ts: String,
    pub level: String,
    pub event: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Novel {
    pub id: i64,
    pub title: String,
    pub char_count: i64,
    pub encoding: String,
    pub imported_at_ms: i64,
    pub last_read_ms: Option<i64>,
    pub char_offset: i64,
}

impl Novel {
    /// 0.0–1.0 的阅读进度
    pub fn progress(&self) -> f32 {
        if self.char_count <= 0 {
            return 0.0;
        }
        (self.char_offset as f32 / self.char_count as f32).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub ordinal: i64,
    pub title: String,
    pub char_offset: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SystemInfo {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub user: String,
    pub app_version: String,
    pub data_dir: String,
}

impl SystemInfo {
    pub fn collect(data_dir: &std::path::Path) -> Self {
        let os_version = os_version_string();
        Self {
            os: fancy_os_name(),
            os_version,
            arch: std::env::consts::ARCH.to_string(),
            user: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_else(|_| "unknown".to_string()),
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            data_dir: data_dir.display().to_string(),
        }
    }
}

fn fancy_os_name() -> String {
    match std::env::consts::OS {
        "macos" => "macOS".to_string(),
        "windows" => "Windows".to_string(),
        "linux" => "Linux".to_string(),
        other => other.to_string(),
    }
}

fn os_version_string() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            && out.status.success() {
                let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !v.is_empty() {
                    return v;
                }
            }
    }
    std::env::consts::OS.to_string()
}

/// 版本比较：`1.0.10` > `1.0.9`；忽略前缀 v、忽略预发布后缀。
pub fn version_is_newer(candidate: &str, current: &str) -> Result<bool> {
    fn parts(v: &str) -> Vec<u64> {
        v.trim()
            .trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse::<u64>().unwrap_or(0))
            .collect()
    }
    if current.trim().is_empty() || candidate.trim().is_empty() {
        bail!("版本号不能为空");
    }
    let (a, b) = (parts(candidate), parts(current));
    let n = a.len().max(b.len());
    for i in 0..n {
        let x = *a.get(i).unwrap_or(&0);
        let y = *b.get(i).unwrap_or(&0);
        if x != y {
            return Ok(x > y);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(version_is_newer("v1.0.5", "1.0.4").unwrap());
        assert!(version_is_newer("1.0.10", "1.0.9").unwrap());
        assert!(!version_is_newer("1.0.4", "1.0.4").unwrap());
        assert!(!version_is_newer("v0.9", "1.0.0").unwrap());
        assert!(version_is_newer("1.0.6-beta", "1.0.5").unwrap());
        assert!(version_is_newer("1.1", "1.0.9").unwrap());
    }

    #[test]
    fn trigger_time_parsing_falls_back() {
        let mut c = ShutdownConfig::default();
        assert_eq!(c.trigger_time(), NaiveTime::from_hms_opt(18, 0, 0).unwrap());
        c.time_hhmm = "07:05".into();
        assert_eq!(c.trigger_time(), NaiveTime::from_hms_opt(7, 5, 0).unwrap());
        c.time_hhmm = "garbage".into();
        assert_eq!(c.trigger_time(), NaiveTime::from_hms_opt(18, 0, 0).unwrap());
    }

    #[test]
    fn mode_roundtrip() {
        for m in [
            ShutdownMode::Off,
            ShutdownMode::Once,
            ShutdownMode::Daily,
            ShutdownMode::Workday,
        ] {
            assert_eq!(ShutdownMode::parse(m.as_str()), m);
        }
    }

    #[test]
    fn novel_progress_clamped() {
        let n = Novel {
            id: 1,
            title: "t".into(),
            char_count: 100,
            encoding: "UTF-8".into(),
            imported_at_ms: 0,
            last_read_ms: None,
            char_offset: 250,
        };
        assert_eq!(n.progress(), 1.0);
    }
}
