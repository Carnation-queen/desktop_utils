//! 无头截图：用 egui_kittest 把每个页面渲染成 PNG（不打开任何窗口）。
//!
//! 只在设置 `DU_SHOTS=<输出目录>` 时运行：
//!
//! ```bash
//! DU_SHOTS=/tmp/du_shots cargo test render_all_tabs -- --nocapture
//! ```
//!
//! 每个页面都会出浅色 + 深色两张，用来检查对比度和对齐。

use crate::app::{App, OpenBook, ReaderState, Tab};
use crate::db::Db;
use crate::model::{HolidayKind, Lang, ShutdownMode};
use chrono::NaiveDate;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const SIZE: (f32, f32) = (940.0, 680.0);

fn seed_sample_data(db: &Db) {
    let dates = [
        ("2026-01-01", HolidayKind::Holiday),
        ("2026-02-14", HolidayKind::Workday),
        ("2026-02-17", HolidayKind::Holiday),
        ("2026-02-18", HolidayKind::Holiday),
        ("2026-04-05", HolidayKind::Holiday),
        ("2026-05-01", HolidayKind::Holiday),
        ("2026-06-19", HolidayKind::Holiday),
        ("2026-10-01", HolidayKind::Holiday),
    ];
    db.with(|c| {
        for (d, k) in dates {
            let date = NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap();
            c.execute(
                "INSERT OR REPLACE INTO holidays (date, year, kind, note, imported_at_ms)
                 VALUES (?1, ?2, ?3, NULL, 0)",
                rusqlite::params![
                    date.format("%Y-%m-%d").to_string(),
                    chrono::Datelike::year(&date),
                    k.as_str()
                ],
            )?;
        }
        Ok(())
    })
    .unwrap();

    let dir = std::env::temp_dir().join("du_shot_book");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("示例小说.txt");
    let text = "示例小说\n\n第一章 开端\n他醒来的时候，窗外的雨还在下，屋檐上的水滴一颗一颗砸在青石板上。\n\
                他坐起身，摸了摸枕头边的剑。\n\n第二章 转折\n他决定不再等了。\n\n番外\n后来他们都很好。\n";
    std::fs::write(&path, text).unwrap();
    let _ = crate::service::novel::import_txt(db, &path);

    let mut cfg = crate::service::settings::load_shutdown(db).unwrap();
    cfg.mode = ShutdownMode::Workday;
    cfg.time_hhmm = "18:30".into();
    crate::service::settings::save_shutdown(db, &cfg).unwrap();

    let _ = crate::service::audit::info(db, "app_start", Some("version=1.0.5 os=macos".to_string()));
    let _ = crate::service::audit::info(
        db,
        "scheduler_start",
        Some("osascript -e 'tell app \"System Events\" to shut down'".to_string()),
    );
    let _ = crate::service::audit::warn(
        db,
        "once_missed",
        Some("错过的一次性关机任务已自动取消（原定 2026-12-13 18:00:00）".to_string()),
    );
    let _ = crate::service::audit::info(
        db,
        "shutdown_dry_run",
        Some("mode=workday 计划触发=2026-12-14 18:30:00.000 实际触发=2026-12-14 18:30:00.114".to_string()),
    );
}

/// 渲染一帧并保存 PNG。
fn shoot<S>(
    name: &str,
    out: &Path,
    theme: egui::Theme,
    state: S,
    mut draw: impl FnMut(&mut egui::Ui, &mut S) + 'static,
) -> S
where
    S: 'static,
{
    let mut styled = false;
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::Vec2::new(SIZE.0, SIZE.1))
        .with_accessibility_check(false)
        .build_ui_state(
            move |ui, state: &mut S| {
                if !styled {
                    crate::theme::install(ui.ctx());
                    crate::fonts::install(ui.ctx());
                    ui.ctx().set_theme(theme);
                    styled = true;
                }
                draw(ui, state);
            },
            state,
        );
    harness.run();
    harness.run();
    let img = harness.render().expect("render failed");
    let path = out.join(format!("{name}.png"));
    img.save(&path).expect("save png");
    println!("wrote {}", path.display());
    harness.into_state()
}

#[test]
fn render_all_tabs() {
    let Ok(out_dir) = std::env::var("DU_SHOTS") else {
        return; // 默认跳过
    };
    let out = PathBuf::from(out_dir);
    std::fs::create_dir_all(&out).unwrap();

    let home = tempfile::tempdir().unwrap();
    // 安全：测试进程内设置环境变量，只影响本次测试
    unsafe {
        std::env::set_var("DESKTOP_UTILS_HOME", home.path());
    }
    let db = Db::open_default().unwrap();
    seed_sample_data(&db);

    let mut app = App::new(db.clone()).unwrap();
    app.settings.language = Lang::Zh;
    app.messages = crate::i18n::Messages::load(&app.db, Lang::Zh).unwrap();

    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let suffix = if matches!(theme, egui::Theme::Dark) {
            "dark"
        } else {
            "light"
        };
        for (tab_name, tab) in [
            ("system", Tab::System),
            ("schedule", Tab::Schedule),
            ("holidays", Tab::Holidays),
            ("settings", Tab::Settings),
            ("about", Tab::About),
        ] {
            app.tab = tab;
            let name = format!("{tab_name}-{suffix}");
            app = shoot(&name, &out, theme, app, |ui, app: &mut App| {
                app.draw_shell(ui)
            });
        }
    }

    // --- 小说阅读器：书库 ---
    let messages = app.messages.clone();
    let mut reader = ReaderState::new();
    reader.books = crate::service::novel::list(&db).unwrap();
    reader.font_size = 17.0;
    let library = Arc::new(Mutex::new(reader));
    let st = library.clone();
    let db2 = db.clone();
    let m2 = messages.clone();
    let _ = shoot("novel-library-dark", &out, egui::Theme::Dark, st, move |ui, st| {
        crate::ui::novel_window::draw(ui, &db2, &m2, st)
    });

    // --- 小说阅读器：正文（带目录） ---
    let books = crate::service::novel::list(&db).unwrap();
    if let Some(b) = books.first() {
        let text = crate::service::novel::content(&db, b.id).unwrap();
        let chapters = crate::service::novel::chapters(&db, b.id).unwrap();
        let mut rs = ReaderState::new();
        rs.books = books.clone();
        rs.font_size = 17.0;
        rs.show_toc = true;
        rs.book = Some(OpenBook {
            id: b.id,
            title: b.title.clone(),
            text: Arc::new(text),
            chapters,
            start_char: 0,
        });
        let reading = Arc::new(Mutex::new(rs));
        let st = reading.clone();
        let db2 = db.clone();
        let m2 = messages.clone();
        let _ = shoot("novel-reader-dark", &out, egui::Theme::Dark, st, move |ui, st| {
            crate::ui::novel_window::draw(ui, &db2, &m2, st)
        });
    }

    // --- 审计日志窗口 ---
    let log_state = Arc::new(Mutex::new(crate::ui::log_window::LogState::default()));
    let st = log_state.clone();
    let db2 = db.clone();
    let m2 = messages.clone();
    let _ = shoot("audit-log-dark", &out, egui::Theme::Dark, st, move |ui, st| {
        crate::ui::log_window::draw(ui, &db2, &m2, st)
    });
}
