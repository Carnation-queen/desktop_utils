//! desktop_utils（Rust + egui 重写版）
//!
//! 配置、节假日、审计日志、小说正文全部存 SQLite：`~/.desktop_utils/desktop_utils.db`。
//! 目标平台当前只做 macOS；关机命令按 `cfg(target_os)` 分派，其它平台保留实现但未验证。

mod app;
mod db;
mod fonts;
mod i18n;
mod icon;
mod model;
mod service;
mod theme;
mod tray;
mod ui;
#[cfg(test)]
mod ui_shots;

use db::Db;

/// `--check`：只初始化数据库并打印状态，**不启动 GUI**（无窗口、不会触发关机）。
fn main_check() -> anyhow::Result<()> {
    let db = Db::open_default()?;
    let cfg = service::settings::load_shutdown(&db)?;
    let app = service::settings::load_settings(&db)?;
    let holidays = service::holiday::kind_map(&db)?;
    let now = chrono::Local::now();
    let next = service::scheduler::next_run(now, &cfg, &holidays);

    println!("db            : {}", db.path().map(|p| p.display().to_string()).unwrap_or_default());
    println!("version       : {}", env!("CARGO_PKG_VERSION"));
    println!("schema        : {}", db.get_meta("schema_version")?.unwrap_or_default());
    println!("mode          : {} ({})", cfg.mode, cfg.time_hhmm);
    println!("dry_run       : {}", app.shutdown_dry_run);
    println!("language      : {}", app.language.as_str());
    println!("holidays      : {} 条", service::holiday::count(&db)?);
    println!("novels        : {} 本", service::novel::list(&db)?.len());
    println!("audit entries : {} 条", service::audit::count(&db)?);
    println!(
        "next shutdown : {}",
        next.map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(|| "-".to_string())
    );
    println!("shutdown cmd  : {}", service::shutdown::plan());
    Ok(())
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--check") {
        if let Err(e) = main_check() {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let db = match Db::open_default() {
        Ok(db) => db,
        Err(e) => {
            eprintln!("无法初始化数据库: {e:#}");
            std::process::exit(1);
        }
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([820.0, 580.0])
            .with_min_inner_size([660.0, 460.0])
            .with_title("Desktop Utils")
            .with_icon(icon::egui_icon(64)),
        ..Default::default()
    };

    eframe::run_native(
        "desktop_utils",
        options,
        Box::new(move |cc| {
            // 主题 + 中文兜底字体（egui 默认字体没有汉字字形）
            theme::install(&cc.egui_ctx);
            let cjk = fonts::install(&cc.egui_ctx);
            let app = app::App::new(db)
                .map_err(|e| Box::<dyn std::error::Error + Send + Sync>::from(e.to_string()))?;
            if !cjk {
                eprintln!("警告：没有找到可用的中文字体，界面里的汉字可能显示为方框");
            }
            Ok(Box::new(app))
        }),
    )
}
