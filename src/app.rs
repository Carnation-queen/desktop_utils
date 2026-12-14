//! 应用状态与主循环。

use crate::db::Db;
use crate::i18n::Messages;
use crate::model::{AppSettings, Holiday, HolidayKind, Novel, ShutdownConfig, ShutdownMode, SystemInfo};
use crate::service::{audit, autostart, scheduler, settings, update};
use crate::ui;
use crate::theme;
use anyhow::Result;
use chrono::{Local, NaiveDate, NaiveDateTime, NaiveTime};
use egui::{Context, ViewportCommand};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    System,
    Schedule,
    Holidays,
    Settings,
    About,
}

/// 阅读器状态：独立视口的闭包要求 `'static`，所以放在 Arc<Mutex<..>> 里共享。
#[derive(Default)]
pub struct ReaderState {
    pub book: Option<OpenBook>,
    pub books: Vec<Novel>,
    pub selected: Option<i64>,
    pub page_chars: usize,
    pub font_size: f32,
    pub rename_buf: String,
    pub show_toc: bool,
}

pub struct OpenBook {
    pub id: i64,
    pub title: String,
    pub text: Arc<String>,
    pub chapters: Vec<crate::model::Chapter>,
    pub start_char: usize,
}

impl ReaderState {
    pub fn new() -> Self {
        Self {
            page_chars: 800,
            font_size: 18.0,
            show_toc: true,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UpdateState {
    pub checking: bool,
    pub info: Option<update::UpdateInfo>,
    pub error: Option<String>,
    pub downloaded: Option<PathBuf>,
}

pub struct App {
    pub db: Db,
    pub messages: Messages,
    pub settings: AppSettings,
    pub shutdown_cfg: ShutdownConfig,
    pub holidays: Vec<Holiday>,
    pub sys: SystemInfo,
    pub tab: Tab,
    pub scheduler: Option<scheduler::Scheduler>,
    pub status: scheduler::SchedulerStatus,

    // 表单缓冲
    pub time_edit: String,
    pub once_date_edit: String,
    pub once_time_edit: String,
    pub import_as_workday: bool,
    pub source_edit: String,

    pub toast: Option<(String, Instant)>,
    pub reminder: Option<i32>,
    pub update_state: UpdateState,
    auto_check_done: bool,
    update_rx: Option<Receiver<Result<update::UpdateInfo>>>,
    download_rx: Option<Receiver<Result<PathBuf>>>,

    pub novel_open: Arc<AtomicBool>,
    pub novel_ui: Arc<Mutex<ReaderState>>,
    pub log_open: Arc<AtomicBool>,

    /// 允许真正退出（否则关窗只是隐藏到托盘）
    pub allow_close: bool,
    pub tray: Option<crate::tray::Tray>,
    last_prune: Instant,
    /// 无头截图测试里用来只安装一次主题（正常运行时不使用）
    #[cfg(test)]
    #[doc(hidden)]
    pub shots_styled: bool,
}

impl App {
    pub fn new(db: Db) -> Result<Self> {
        let data_dir = crate::db::data_dir()?;
        let settings = settings::load_settings(&db)?;
        let messages = Messages::load(&db, settings.language)?;
        let mut shutdown_cfg = settings::load_shutdown(&db)?;
        let _ = scheduler::cancel_missed_once(&db, &mut shutdown_cfg);

        let holidays = crate::service::holiday::list(&db)?;
        let sys = SystemInfo::collect(&data_dir);
        let reminder = crate::service::holiday::reminder_due(&db, Local::now().date_naive())?;
        let _ = audit::prune(&db);
        let _ = audit::info(
            &db,
            audit::event::STARTUP,
            Some(format!(
                "version={} os={} {} arch={} rust={}",
                env!("CARGO_PKG_VERSION"),
                std::env::consts::OS,
                sys.os_version,
                std::env::consts::ARCH,
                env!("CARGO_PKG_VERSION")
            )),
        );

        let time_edit = shutdown_cfg.time_hhmm.clone();
        let (once_date_edit, once_time_edit) = match shutdown_cfg.once_at {
            Some(at) => (
                at.format("%Y-%m-%d").to_string(),
                at.format("%H:%M").to_string(),
            ),
            None => {
                let t = Local::now();
                (
                    t.format("%Y-%m-%d").to_string(),
                    (t + chrono::Duration::minutes(60)).format("%H:%M").to_string(),
                )
            }
        };

        let mut books = crate::service::novel::list(&db)?;
        books.sort_by_key(|b| -b.imported_at_ms);
        let mut reader = ReaderState::new();
        reader.books = books;
        reader.font_size = settings.ui_font_size.max(12.0);

        let source_edit = settings.update_source.clone();
        let scheduler = scheduler::Scheduler::start(db.clone());
        let status = scheduler.status();

        Ok(Self {
            db,
            messages,
            settings,
            shutdown_cfg,
            holidays,
            sys,
            tab: Tab::System,
            scheduler: Some(scheduler),
            status,
            time_edit,
            once_date_edit,
            once_time_edit,
            import_as_workday: false,
            source_edit,
            toast: None,
            reminder,
            update_state: UpdateState::default(),
            auto_check_done: false,
            update_rx: None,
            download_rx: None,
            novel_open: Arc::new(AtomicBool::new(false)),
            novel_ui: Arc::new(Mutex::new(reader)),
            log_open: Arc::new(AtomicBool::new(false)),
            allow_close: false,
            tray: None,
            last_prune: Instant::now(),
            #[cfg(test)]
            shots_styled: false,
        })
    }

    pub fn tr(&self, key: &str) -> String {
        self.messages.tr(key)
    }

    pub fn trf(&self, key: &str, args: &[&str]) -> String {
        self.messages.trf(key, args)
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + std::time::Duration::from_secs(4)));
    }

    pub fn reload_holidays(&mut self) -> Result<()> {
        self.holidays = crate::service::holiday::list(&self.db)?;
        Ok(())
    }

    pub fn apply_shutdown(&mut self) {
        self.shutdown_cfg.time_hhmm = self.time_edit.trim().to_string();
        if self.shutdown_cfg.mode == ShutdownMode::Once {
            match parse_local_dt(&self.once_date_edit, &self.once_time_edit) {
                Some(dt) => self.shutdown_cfg.once_at = Some(dt),
                None => {
                    self.toast = Some((
                        "一次性时间格式应为 YYYY-MM-DD 与 HH:MM".to_string(),
                        Instant::now() + std::time::Duration::from_secs(5),
                    ));
                    return;
                }
            }
        }
        match settings::save_shutdown(&self.db, &self.shutdown_cfg) {
            Ok(()) => {
                let detail = settings::describe(&self.shutdown_cfg);
                let _ = audit::info(&self.db, audit::event::CONFIG_SET, Some(detail));
                let msg = self.tr("set.saved");
                self.toast(msg);
            }
            Err(e) => self.toast(format!("{}: {e}", self.tr("common.error"))),
        }
    }

    pub fn cancel_schedule(&mut self) {
        self.shutdown_cfg.mode = ShutdownMode::Off;
        self.shutdown_cfg.once_at = None;
        let _ = settings::save_shutdown(&self.db, &self.shutdown_cfg);
        let _ = audit::info(&self.db, audit::event::CONFIG_CANCEL, None);
        let msg = self.tr("sched.cancel");
        self.toast(msg);
    }

    pub fn save_settings(&mut self) {
        self.settings.update_source = self.source_edit.clone();
        if let Err(e) = settings::save_settings(&self.db, &self.settings) {
            self.toast(format!("{}: {e}", self.tr("common.error")));
            return;
        }
        // 语言切换立即生效
        if let Ok(m) = Messages::load(&self.db, self.settings.language) {
            self.messages = m;
        }
        // 自启动状态对齐
        let want = self.settings.auto_start;
        if autostart::is_enabled() != want
            && let Err(e) = autostart::set_enabled(want) {
                self.toast(format!("autostart: {e}"));
            }
        {
            let mut r = self.novel_ui.lock().expect("reader poisoned");
            r.font_size = self.settings.ui_font_size.max(12.0);
        }
        let msg = self.tr("set.saved");
        self.toast(msg);
    }

    pub fn import_holidays(&mut self) {
        let kind = if self.import_as_workday {
            HolidayKind::Workday
        } else {
            HolidayKind::Holiday
        };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Excel", &["xlsx", "xls"])
            .set_title(self.tr("holiday.import"))
            .pick_file()
        else {
            return;
        };
        match crate::service::holiday::import_xlsx(&self.db, &path, kind) {
            Ok(out) => {
                let _ = self.reload_holidays();
                let msg = self.trf("holiday.imported", &[&out.imported.to_string()]);
                self.toast(msg);
            }
            Err(e) => self.toast(format!("{}: {e}", self.tr("common.error"))),
        }
    }

    pub fn check_updates(&mut self) {
        if self.update_state.checking {
            return;
        }
        let (tx, rx) = channel();
        let source = self.settings.update_source.clone();
        let current = env!("CARGO_PKG_VERSION").to_string();
        std::thread::spawn(move || {
            let _ = tx.send(update::check(&source, &current));
        });
        self.update_rx = Some(rx);
        self.update_state.checking = true;
        self.update_state.error = None;
    }

    pub fn download_update(&mut self) {
        let Some(asset) = self
            .update_state
            .info
            .as_ref()
            .and_then(|i| i.asset.clone())
        else {
            return;
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(update::download(&asset));
        });
        self.download_rx = Some(rx);
    }

    fn poll_channels(&mut self, ctx: &Context) {
        if let Some(rx) = &self.update_rx {
            if let Ok(res) = rx.try_recv() {
                self.update_state.checking = false;
                match res {
                    Ok(info) => {
                        let _ = crate::service::audit::info(
                            &self.db,
                            crate::service::audit::event::UPDATE_CHECK,
                            Some(format!(
                                "current={} latest={} newer={}",
                                info.current, info.latest, info.is_newer
                            )),
                        );
                        if info.is_newer {
                            let msg = self.trf("about.new_version", &[&info.latest]);
                            self.toast(msg);
                        }
                        self.update_state.info = Some(info);
                    }
                    Err(e) => self.update_state.error = Some(e.to_string()),
                }
                self.update_rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        if let Some(rx) = &self.download_rx {
            if let Ok(res) = rx.try_recv() {
                match res {
                    Ok(p) => {
                        let _ = crate::service::audit::info(
                            &self.db,
                            crate::service::audit::event::UPDATE_DOWNLOAD,
                            Some(p.display().to_string()),
                        );
                        let msg = self.trf("about.downloaded", &[&p.display().to_string()]);
                        self.toast(msg);
                        self.update_state.downloaded = Some(p);
                    }
                    Err(e) => self.toast(format!("{}: {e}", self.tr("common.error"))),
                }
                self.download_rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
        }
    }

    /// 从托盘拿事件（托盘在主线程创建，事件通过静态 receiver 送过来）。
    fn poll_tray(&mut self, ctx: &Context) {
        if self.tray.is_none() {
            self.tray = crate::tray::Tray::build(self.tr("app.title"));
        }
        let Some(tray) = &self.tray else { return };
        while let Ok(ev) = tray.rx.try_recv() {
            match ev {
                crate::tray::TrayEvent::Show => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                crate::tray::TrayEvent::Novel => {
                    self.novel_open.store(true, Ordering::Relaxed);
                }
                crate::tray::TrayEvent::Exit => {
                    self.allow_close = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(400));
    }

    fn handle_hotkeys(&mut self, ctx: &Context) {
        use egui::{Key, Modifiers};
        if ctx.input_mut(|i| {
            i.consume_key(
                Modifiers {
                    ctrl: true,
                    alt: true,
                    shift: true,
                    ..Default::default()
                },
                Key::F12,
            )
        }) {
            let now = !self.novel_open.load(Ordering::Relaxed);
            self.novel_open.store(now, Ordering::Relaxed);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12)) {
            let now = !self.log_open.load(Ordering::Relaxed);
            self.log_open.store(now, Ordering::Relaxed);
        }
        // ESC 关掉日志窗（日志窗内自己处理）
    }

    fn housekeeping(&mut self) {
        if self.last_prune.elapsed() > std::time::Duration::from_secs(3600) {
            let _ = audit::prune(&self.db);
            self.last_prune = Instant::now();
        }
        self.status = self
            .scheduler
            .as_ref()
            .map(|s| s.status())
            .unwrap_or_default();
    }
}

impl eframe::App for App {
    /// 不画任何 UI 的逻辑（托盘事件、后台线程结果、热键、定时任务状态）。
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // 字号设置实时生效（正文用 ReaderState 的独立字号）
        let base = self.settings.ui_font_size.clamp(12.0, 20.0);
        ctx.all_styles_mut(|style| {
            style.text_styles.insert(
                egui::TextStyle::Body,
                egui::FontId::proportional(base),
            );
            style.text_styles.insert(
                egui::TextStyle::Button,
                egui::FontId::proportional(base),
            );
            style.text_styles.insert(
                egui::TextStyle::Small,
                egui::FontId::proportional(base * 0.88),
            );
            style.text_styles.insert(
                egui::TextStyle::Heading,
                egui::FontId::proportional(base * 1.55),
            );
            style.text_styles.insert(
                egui::TextStyle::Monospace,
                egui::FontId::monospace(base * 0.92),
            );
        });

        self.housekeeping();
        self.poll_tray(ctx);
        self.poll_channels(ctx);
        self.handle_hotkeys(ctx);

        // 第一次启动时的自动检查更新（只尝试一次，失败也不重试，避免刷 API）
        if self.settings.auto_update_check
            && !self.auto_check_done
            && self.tray.is_some()
            && !self.update_state.checking
        {
            self.auto_check_done = true;
            self.check_updates();
        }

        // 关窗 → 藏到托盘
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw_shell(ui);
    }

    fn on_exit(&mut self) {
        let _ = audit::info(&self.db, audit::event::EXIT, Some("normal exit".to_string()));
        self.scheduler = None;
    }
}

impl App {
    /// 外壳：侧边栏 + 底部提示条 + 内容区（eframe 与无头截图测试共用）。
    pub fn draw_shell(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let p = theme::palette(&ctx);

        // ---- 侧边栏：品牌 + 导航 + 底部状态 ----
        egui::Panel::left("sidebar")
            .exact_size(212.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.card)
                    .inner_margin(egui::Margin::symmetric(12, 16)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // 用代码画的圆角 logo，避免依赖图片资源
                    let (rect, _) = ui.allocate_exact_size(
                        egui::Vec2::new(30.0, 30.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(rect, egui::CornerRadius::same(9), p.accent);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "D",
                        egui::FontId::proportional(16.0),
                        egui::Color32::WHITE,
                    );
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Desktop Utils")
                                .size(14.0)
                                .strong()
                                .color(p.text),
                        );
                        ui.label(
                            egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(10.5)
                                .color(p.muted),
                        );
                    });
                });

                ui.add_space(20.0);

                for (tab, key) in [
                    (Tab::System, "tab.system"),
                    (Tab::Schedule, "tab.schedule"),
                    (Tab::Holidays, "tab.holidays"),
                    (Tab::Settings, "tab.settings"),
                    (Tab::About, "tab.about"),
                ] {
                    let label = self.tr(key);
                    if theme::nav_item(ui, &label, self.tab == tab).clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(3.0);
                }

                // 底部：调度状态 + 快捷键提示
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(8.0);
                    let (text, color) = if !self.status.armed {
                        (self.tr("sched.status.off"), p.muted)
                    } else if self.status.dry_run {
                        (self.tr("sched.status.dry"), p.warn)
                    } else {
                        (self.tr("sched.status.armed"), p.success)
                    };
                    ui.horizontal(|ui| theme::pill(ui, &text, color));
                });
            });

        // ---- 底部提示条：吐司 + 下次触发 ----
        egui::Panel::bottom("statusbar")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(22, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some((msg, until)) = &self.toast
                        && Instant::now() < *until
                    {
                        ui.label(
                            egui::RichText::new(msg).size(12.0).color(p.accent),
                        );
                    } else if !self.status.next_run_local.is_empty() {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} {}",
                                self.tr("sched.next"),
                                self.status.next_run_local
                            ))
                            .size(11.5)
                            .color(p.muted),
                        );
                    }
                });
            });

        // ---- 内容区 ----
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(24, 20)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::System => ui::main_window::system_tab(ui, self),
                        Tab::Schedule => ui::main_window::schedule_tab(ui, self),
                        Tab::Holidays => ui::main_window::holidays_tab(ui, self),
                        Tab::Settings => ui::main_window::settings_tab(ui, self),
                        Tab::About => ui::main_window::about_tab(ui, self),
                    });
            });

        if let Some(year) = self.reminder {
            let msg = self.trf("holiday.reminder", &[&year.to_string()]);
            egui::Window::new(self.tr("tab.holidays"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, [0.0, 60.0])
                .show(&ctx, |ui| {
                    ui.label(msg);
                    if ui.button(self.tr("common.ok")).clicked() {
                        self.reminder = None;
                    }
                });
        }

        if self.novel_open.load(Ordering::Relaxed) {
            ui::novel_window::show(&ctx, self.db.clone(), self.messages.clone(), self.novel_ui.clone(), self.novel_open.clone());
        }
        if self.log_open.load(Ordering::Relaxed) {
            ui::log_window::show(&ctx, self.db.clone(), self.messages.clone(), self.log_open.clone());
        }
    }

}

fn parse_local_dt(date: &str, time: &str) -> Option<chrono::DateTime<Local>> {
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
    let t = NaiveTime::parse_from_str(time.trim(), "%H:%M").ok()?;
    let naive = NaiveDateTime::new(d, t);
    use chrono::TimeZone;
    Local.from_local_datetime(&naive).single()
}

