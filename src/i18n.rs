//! 国际化：文案存在 SQLite 的 `i18n` 表里，启动时读进内存。
//!
//! 中英两套 key 必须一致（`key_sets_match` 测试守住），缺 key 时回退中文，
//! 中文也缺就直接显示 key 本身，方便发现漏翻。

use crate::db::Db;
use crate::model::{Lang, ResolvedLang};
use anyhow::Result;
use std::collections::HashMap;

/// 中文（同时也是回退语言）与英文的完整文案表。
pub const MESSAGES: &[(&str, &str, &str)] = &[
    ("app.title", "桌面小工具", "Desktop Utils"),
    ("app.subtitle", "托盘常驻 · 定时关机 · 摸鱼看书", "Tray · Scheduled shutdown · Novel reader"),
    ("tab.system", "系统信息", "System Info"),
    ("tab.schedule", "定时关机", "Shutdown"),
    ("tab.holidays", "节假日", "Holidays"),
    ("tab.settings", "设置", "Settings"),
    ("tab.about", "关于", "About"),
    ("sys.os", "系统", "OS"),
    ("sys.version", "系统版本", "OS version"),
    ("sys.arch", "架构", "Architecture"),
    ("sys.user", "当前用户", "User"),
    ("sys.app_version", "程序版本", "App version"),
    ("sys.data_dir", "数据目录", "Data dir"),
    ("sys.subtitle", "当前运行环境与数据位置", "Runtime environment and data location"),
    ("sys.runtime", "运行环境", "Runtime"),
    ("sys.how", "关机如何执行", "How shutdown runs"),
    ("sys.badge.sqlite", "单一 SQLite 存储", "Single SQLite store"),
    ("sys.badge.runtime", "无运行时依赖", "No runtime dependency"),
    ("sys.badge.tray", "托盘常驻", "Lives in the menu bar"),
    ("sched.subtitle", "到点自动关机，默认只演练、不真关", "Shut down on schedule; dry-run by default"),
    ("sched.mode.hint", "工作日模式会跳过节假日", "Workday mode skips holidays"),
    ("sched.off.hint", "当前不会自动关机。选择一个模式后按保存。", "Nothing will be shut down. Pick a mode and save."),
    ("sched.dry_run.banner", "演练模式已开启：到点只写审计日志，不会真的关机。", "Dry run is on: the timer only writes an audit entry, no real shutdown."),
    ("sched.status", "当前状态", "Status"),
    ("sched.tick", "检查频率 / 宽限", "Tick / grace"),
    ("set.subtitle", "自启动、更新与界面外观", "Startup, updates and appearance"),
    ("set.group.startup", "启动与更新", "Startup & updates"),
    ("set.group.appearance", "外观", "Appearance"),
    ("set.group.safety", "安全", "Safety"),
    ("about.subtitle", "版本、更新源与设计说明", "Version, update source and design notes"),
    ("about.design", "实现说明", "Design"),
    ("about.design.body", "Rust + egui 重写：单二进制、无运行时；配置、节假日、小说正文与审计日志全部存在同一个 SQLite 库里；UI 自带中英文与浅/深色主题。", "Rust + egui rewrite: single binary, no runtime. Config, holidays, novel text and the audit log all live in one SQLite file. Bilingual UI with light/dark themes."),
    ("holiday.kind.holiday", "放假日", "Holiday"),
    ("holiday.kind.workday", "调休上班", "Make-up workday"),
    ("holiday.empty.hint", "导入国务院放假安排 Excel（第一个工作表的第一列）。", "Import the official holiday Excel (first column of the first sheet)."),
    ("mode.label", "关机模式", "Mode"),
    ("mode.off", "关闭", "Off"),
    ("mode.once", "单次", "Once"),
    ("mode.daily", "每天", "Daily"),
    ("mode.workday", "仅工作日", "Workday"),
    ("sched.once_at", "一次性时间", "One-shot date & time"),
    ("sched.time", "每天时间（HH:MM）", "Time (HH:MM)"),
    ("sched.save", "保存", "Save"),
    ("sched.cancel", "取消定时", "Cancel schedule"),
    ("sched.last_fired", "上次触发", "Last fired"),
    ("sched.next", "下次触发", "Next run"),
    ("sched.never", "从未", "never"),
    ("sched.dry_run", "演练模式（只记日志，不真关机）", "Dry run (log only, no real shutdown)"),
    ("sched.dry_run.hint", "默认开启。确认无误后再关掉它，才会真的执行关机。", "On by default. Turn it off only when you are sure."),
    ("sched.status.off", "定时关机已关闭", "Scheduler off"),
    ("sched.status.armed", "已武装：到点执行", "Armed"),
    ("sched.status.dry", "已武装（演练模式）", "Armed (dry run)"),
    ("holiday.import", "从 Excel 导入", "Import from Excel"),
    ("holiday.import.hint", "读取第一个工作表的第一列日期（也支持文本日期）。", "Reads dates from the first column of the first sheet."),
    ("holiday.as_workday", "按“调休上班日”导入（默认是放假日）", "Import as make-up workday (default: holiday)"),
    ("holiday.col.date", "日期", "Date"),
    ("holiday.col.weekday", "星期", "Weekday"),
    ("holiday.col.kind", "类型", "Type"),
    ("holiday.delete", "删除选中", "Delete selected"),
    ("holiday.empty", "还没有导入任何日期。", "No dates imported yet."),
    ("holiday.count", "共 {0} 条", "{0} entries"),
    ("holiday.imported", "已导入 {0} 条", "Imported {0} entries"),
    ("holiday.reminder", "已进入 {0} 年，建议重新导入当年的放假安排。", "It is {0} — please re-import this year's holidays."),
    ("set.autostart", "登录时自动启动", "Start at login"),
    ("set.autostart.hint", "macOS 下写入 ~/Library/LaunchAgents 的 LaunchAgent，路径随程序位置自动刷新。", "Writes a LaunchAgent under ~/Library/LaunchAgents; the path follows the app location."),
    ("set.autoupdate", "启动时自动检查更新", "Check for updates at startup"),
    ("set.update_source", "更新源（owner/repo）", "Update source (owner/repo)"),
    ("set.language", "界面语言", "Interface language"),
    ("set.language.system", "跟随系统", "Follow system"),
    ("set.language.zh", "简体中文", "简体中文"),
    ("set.language.en", "English", "English"),
    ("set.font_size", "界面字号", "Font size"),
    ("set.saved", "设置已保存", "Settings saved"),
    ("about.version", "当前版本", "Version"),
    ("about.check", "检查更新", "Check for updates"),
    ("about.checking", "检查中…", "Checking…"),
    ("about.up_to_date", "已是最新版本", "You are up to date"),
    ("about.new_version", "发现新版本 {0}", "New version {0} available"),
    ("about.download", "下载安装包", "Download installer"),
    ("about.downloaded", "已下载到 {0}", "Downloaded to {0}"),
    ("about.source", "发布页", "Releases"),
    ("novel.title", "小说阅读器", "Novel Reader"),
    ("novel.reading", "阅读中", "Reading"),
    ("novel.library", "书库", "Library"),
    ("novel.import", "导入 txt", "Import .txt"),
    ("novel.empty", "书库是空的，先导入一个 txt 吧。", "Library is empty — import a .txt first."),
    ("novel.open", "阅读", "Read"),
    ("novel.rename", "重命名", "Rename"),
    ("novel.delete", "删除", "Delete"),
    ("novel.prev", "上一页", "Prev"),
    ("novel.next", "下一页", "Next"),
    ("novel.contents", "目录", "Contents"),
    ("novel.close", "关闭", "Close"),
    ("novel.progress", "进度", "Progress"),
    ("novel.no_chapter", "未识别到章节", "No chapters detected"),
    ("novel.chars", "{0} 字", "{0} chars"),
    ("novel.font_dec", "A−", "A−"),
    ("novel.font_inc", "A＋", "A＋"),
    ("log.title", "关机审计日志", "Shutdown Audit Log"),
    ("log.refresh", "刷新", "Refresh"),
    ("log.clear", "清空日志", "Clear log"),
    ("log.empty", "暂无记录。", "No records."),
    ("log.retention", "自动保留最近 30 天", "Keeps the last 30 days"),
    ("tray.show", "显示主窗口", "Show main window"),
    ("tray.exit", "退出", "Exit"),
    ("tray.novel", "小说阅读器", "Novel Reader"),
    ("common.ok", "确定", "OK"),
    ("common.cancel", "取消", "Cancel"),
    ("common.delete", "删除", "Delete"),
    ("common.error", "出错了", "Error"),
    ("common.time", "时间", "Time"),
    ("common.event", "事件", "Event"),
    ("common.detail", "详情", "Detail"),
    ("common.level", "级别", "Level"),
    ("hint.hotkeys", "F12 日志 · Ctrl+Alt+Shift+F12 阅读", "F12 log · Ctrl+Alt+Shift+F12 reader"),
];

pub fn seed(db: &Db) -> Result<()> {
    db.with(|c| {
        let mut stmt = c.prepare(
            "INSERT OR IGNORE INTO i18n (locale, key, value) VALUES (?1, ?2, ?3)",
        )?;
        for (key, zh, en) in MESSAGES {
            stmt.execute(rusqlite::params!["zh", key, zh])?;
            stmt.execute(rusqlite::params!["en", key, en])?;
        }
        Ok(())
    })
}

#[derive(Debug, Clone)]
pub struct Messages {
    locale: ResolvedLang,
    zh: HashMap<String, String>,
    en: HashMap<String, String>,
}

impl Messages {
    pub fn load(db: &Db, lang: Lang) -> Result<Self> {
        let mut zh = HashMap::new();
        let mut en = HashMap::new();
        db.with(|c| {
            let mut stmt = c.prepare("SELECT locale, key, value FROM i18n")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (locale, key, value) = row?;
                match locale.as_str() {
                    "en" => {
                        en.insert(key, value);
                    }
                    _ => {
                        zh.insert(key, value);
                    }
                }
            }
            Ok(())
        })?;
        Ok(Self {
            locale: lang.resolved(),
            zh,
            en,
        })
    }

    pub fn locale(&self) -> ResolvedLang {
        self.locale
    }

    /// 取文案；`{0}`, `{1}` 用于参数替换。
    pub fn tr(&self, key: &str) -> String {
        let table = match self.locale {
            ResolvedLang::Zh => &self.zh,
            ResolvedLang::En => &self.en,
        };
        table
            .get(key)
            .or_else(|| self.zh.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    pub fn trf(&self, key: &str, args: &[&str]) -> String {
        let mut s = self.tr(key);
        for (i, a) in args.iter().enumerate() {
            s = s.replace(&format!("{{{i}}}"), a);
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_sets_match() {
        let mut zh: Vec<&str> = MESSAGES.iter().map(|(k, _, _)| *k).collect();
        let mut en: Vec<&str> = MESSAGES.iter().map(|(k, _, _)| *k).collect();
        zh.sort_unstable();
        en.sort_unstable();
        // 同一份元组天然一致，这里额外守住"没有重复 key"
        let mut dedup = zh.clone();
        dedup.dedup();
        assert_eq!(zh.len(), dedup.len(), "存在重复的 i18n key");
    }

    #[test]
    fn no_empty_strings() {
        for (k, zh, en) in MESSAGES {
            assert!(!zh.trim().is_empty(), "中文缺失: {k}");
            assert!(!en.trim().is_empty(), "英文缺失: {k}");
        }
    }

    #[test]
    fn every_key_used_in_source_exists() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let known: std::collections::HashSet<&str> =
            MESSAGES.iter().map(|(k, _, _)| *k).collect();

        let mut missing = Vec::new();
        for f in files {
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            for pat in [".tr(\"", "trf(\""] {
                let mut rest = text.as_str();
                while let Some(idx) = rest.find(pat) {
                    rest = &rest[idx + pat.len()..];
                    if let Some(end) = rest.find('"') {
                        let key = &rest[..end];
                        // 测试自身的占位 key
                        if key == "no.such.key" {
                            continue;
                        }
                        if !known.contains(key) {
                            missing.push(format!("{key} (in {:?})", f.file_name().unwrap()));
                        }
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "源码里用到但没定义文案: {missing:#?}");
    }

    #[test]
    fn tr_falls_back_to_key_and_formats() {
        let db = Db::open_in_memory().unwrap();
        let m = Messages::load(&db, Lang::Zh).unwrap();
        assert_eq!(m.tr("app.title"), "桌面小工具");
        assert_eq!(m.tr("no.such.key"), "no.such.key");
        assert_eq!(m.trf("holiday.count", &["3"]), "共 3 条");
    }
}
