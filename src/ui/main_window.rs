//! 主窗口五个页面：系统信息 / 定时关机 / 节假日 / 设置 / 关于。
//!
//! 布局：侧边栏导航 + 卡片式内容区（页面标题 → 若干张卡片），
//! 颜色/圆角/按钮样式统一走 `crate::theme`，不用默认 egui 的"调试工具"观感。

use crate::app::App;
use crate::model::{HolidayKind, Lang, ShutdownMode};
use crate::service::{autostart, holiday, shutdown};
use crate::theme::{self, palette};
use egui::{RichText, ScrollArea};

pub fn system_tab(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(ui.ctx());
    theme::page_header(ui, &app.tr("tab.system"), &app.tr("sys.subtitle"));

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("sys.runtime"), "");
        theme::kv_row(
            ui,
            &app.tr("sys.os"),
            &format!("{} {}", app.sys.os, app.sys.os_version),
        );
        theme::kv_row(ui, &app.tr("sys.arch"), &app.sys.arch);
        theme::kv_row(ui, &app.tr("sys.user"), &app.sys.user);
        theme::kv_row(ui, &app.tr("sys.app_version"), &app.sys.app_version);
        theme::kv_row(ui, &app.tr("sys.data_dir"), &app.sys.data_dir);
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("sys.how"), "");
        ui.label(
            RichText::new(shutdown::plan())
                .monospace()
                .size(11.5)
                .color(p.muted),
        );
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            theme::pill(ui, app.tr("sys.badge.sqlite"), p.success);
            theme::pill(ui, app.tr("sys.badge.runtime"), p.accent);
            theme::pill(ui, app.tr("sys.badge.tray"), p.muted);
        });
    });

    ui.add_space(12.0);
    theme::banner(ui, app.tr("hint.hotkeys"), p.accent);
}

pub fn schedule_tab(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(ui.ctx());
    theme::page_header(ui, &app.tr("tab.schedule"), &app.tr("sched.subtitle"));

    if app.settings.shutdown_dry_run {
        theme::banner(ui, app.tr("sched.dry_run.banner"), p.warn);
        ui.add_space(12.0);
    }

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("mode.label"), &app.tr("sched.mode.hint"));
        ui.horizontal(|ui| {
            for m in [
                ShutdownMode::Off,
                ShutdownMode::Once,
                ShutdownMode::Daily,
                ShutdownMode::Workday,
            ] {
                let label = app.tr(m.label_key());
                let selected = app.shutdown_cfg.mode == m;
                let btn = egui::Button::new(
                    RichText::new(label)
                        .size(13.0)
                        .color(if selected { p.accent } else { p.text }),
                )
                .fill(if selected { p.accent_soft } else { p.card_alt })
                .stroke(egui::Stroke::new(
                    1.0,
                    if selected { p.accent } else { p.border },
                ))
                .corner_radius(egui::CornerRadius::same(8))
                .min_size(egui::Vec2::new(84.0, 30.0));
                if ui.add(btn).clicked() {
                    app.shutdown_cfg.mode = m;
                }
            }
        });

        ui.add_space(14.0);

        match app.shutdown_cfg.mode {
            ShutdownMode::Off => {
                ui.label(
                    RichText::new(app.tr("sched.off.hint"))
                        .color(p.muted)
                        .size(12.5),
                );
            }
            ShutdownMode::Once => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(app.tr("sched.once_at")).size(12.5));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.once_date_edit)
                            .desired_width(112.0)
                            .hint_text("YYYY-MM-DD"),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.once_time_edit)
                            .desired_width(64.0)
                            .hint_text("HH:MM"),
                    );
                });
            }
            ShutdownMode::Daily | ShutdownMode::Workday => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(app.tr("sched.time")).size(12.5));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.time_edit)
                            .desired_width(64.0)
                            .hint_text("HH:MM"),
                    );
                    if app.shutdown_cfg.mode == ShutdownMode::Workday {
                        let n = app.holidays.len().to_string();
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(app.trf("holiday.count", &[&n]))
                                .size(12.0)
                                .color(p.muted),
                        );
                    }
                });
            }
        }

        ui.add_space(14.0);
        let dry = app.tr("sched.dry_run");
        ui.checkbox(&mut app.settings.shutdown_dry_run, dry);

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if theme::primary_button(ui, app.tr("sched.save")).clicked() {
                app.apply_shutdown();
                app.save_settings();
            }
            if theme::ghost_button(ui, app.tr("sched.cancel")).clicked() {
                app.cancel_schedule();
            }
        });
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("sched.status"), "");
        ui.horizontal_wrapped(|ui| {
            let (text, color) = if !app.status.armed {
                (app.tr("sched.status.off"), p.muted)
            } else if app.status.dry_run {
                (app.tr("sched.status.dry"), p.warn)
            } else {
                (app.tr("sched.status.armed"), p.success)
            };
            theme::pill(ui, &text, color);
            if !app.status.next_run_local.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        app.tr("sched.next"),
                        app.status.next_run_local
                    ))
                    .size(12.5)
                    .color(p.text),
                );
            }
        });
        ui.add_space(10.0);
        let last = app
            .status
            .last_fired_ms
            .map(crate::service::settings::fmt_ms_full)
            .unwrap_or_else(|| app.tr("sched.never"));
        theme::kv_row(ui, &app.tr("sched.last_fired"), &last);
        theme::kv_row(ui, &app.tr("sched.tick"), "1s / ±90s");
    });
}

pub fn holidays_tab(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(ui.ctx());
    let rows: Vec<_> = app.holidays.clone();
    let count_text = app.trf("holiday.count", &[&rows.len().to_string()]);

    theme::page_header(ui, &app.tr("tab.holidays"), &app.tr("holiday.import.hint"));

    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            if theme::primary_button(ui, app.tr("holiday.import")).clicked() {
                app.import_holidays();
            }
            let as_workday = app.tr("holiday.as_workday");
            ui.checkbox(&mut app.import_as_workday, as_workday);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(count_text).size(12.5).color(p.muted));
            });
        });
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        if rows.is_empty() {
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(app.tr("holiday.empty")).color(p.muted));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(app.tr("holiday.empty.hint"))
                        .size(11.5)
                        .color(p.muted),
                );
            });
            ui.add_space(14.0);
            return;
        }

        let zh = matches!(app.messages.locale(), crate::model::ResolvedLang::Zh);
        let mut to_delete = None;

        ui.horizontal(|ui| {
            for (text, width) in [
                ("#", 40.0),
                (app.tr("holiday.col.date").as_str(), 110.0),
                (app.tr("holiday.col.weekday").as_str(), 64.0),
            ] {
                ui.add_sized(
                    [width, 18.0],
                    egui::Label::new(RichText::new(text).size(11.5).color(p.muted)),
                );
            }
            ui.label(
                RichText::new(app.tr("holiday.col.kind"))
                    .size(11.5)
                    .color(p.muted),
            );
        });
        ui.add_space(4.0);

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .max_height((ui.available_height() - 12.0).max(120.0))
            .show(ui, |ui| {
                for (i, h) in rows.iter().enumerate() {
                    let bg = if i % 2 == 1 {
                        p.card_alt
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    egui::Frame::new()
                        .fill(bg)
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [40.0, 18.0],
                                    egui::Label::new(
                                        RichText::new((i + 1).to_string())
                                            .monospace()
                                            .size(12.0)
                                            .color(p.muted),
                                    ),
                                );
                                ui.add_sized(
                                    [110.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(h.date.format("%Y-%m-%d").to_string())
                                            .monospace()
                                            .size(12.5),
                                    ),
                                );
                                ui.add_sized(
                                    [64.0, 18.0],
                                    egui::Label::new(
                                        RichText::new(super::weekday_label(h.date, zh))
                                            .size(12.5)
                                            .color(p.muted),
                                    ),
                                );
                                let (text, color) = match h.kind {
                                    HolidayKind::Holiday => {
                                        (app.tr("holiday.kind.holiday"), p.muted)
                                    }
                                    HolidayKind::Workday => {
                                        (app.tr("holiday.kind.workday"), p.accent)
                                    }
                                };
                                theme::pill(ui, &text, color);
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("×").size(14.0).color(p.muted),
                                                )
                                                .fill(egui::Color32::TRANSPARENT)
                                                .min_size(egui::Vec2::new(22.0, 20.0)),
                                            )
                                            .clicked()
                                        {
                                            to_delete = Some(h.date);
                                        }
                                    },
                                );
                            });
                        });
                }
            });

        if let Some(d) = to_delete {
            let _ = holiday::delete(&app.db, d);
            let _ = app.reload_holidays();
        }
    });
}

pub fn settings_tab(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(ui.ctx());
    theme::page_header(ui, &app.tr("tab.settings"), &app.tr("set.subtitle"));

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("set.group.startup"), "");
        let autostart_label = app.tr("set.autostart");
        ui.checkbox(&mut app.settings.auto_start, autostart_label);
        ui.label(
            RichText::new(app.tr("set.autostart.hint"))
                .size(11.5)
                .color(p.muted),
        );
        ui.add_space(8.0);
        let on = autostart::is_enabled();
        ui.horizontal(|ui| {
            theme::pill(
                ui,
                if on { "LaunchAgent · on" } else { "LaunchAgent · off" },
                if on { p.success } else { p.muted },
            );
            ui.label(
                RichText::new(autostart::LABEL)
                    .monospace()
                    .size(11.0)
                    .color(p.muted),
            );
        });

        theme::hairline(ui);

        let au = app.tr("set.autoupdate");
        ui.checkbox(&mut app.settings.auto_update_check, au);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(app.tr("set.update_source")).size(12.5));
            ui.add(
                egui::TextEdit::singleline(&mut app.source_edit)
                    .desired_width(240.0)
                    .hint_text("owner/repo"),
            );
        });
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("set.group.appearance"), "");
        ui.horizontal(|ui| {
            ui.label(RichText::new(app.tr("set.language")).size(12.5));
            let current = match app.settings.language {
                Lang::System => app.tr("set.language.system"),
                Lang::Zh => "简体中文".to_string(),
                Lang::En => "English".to_string(),
            };
            egui::ComboBox::from_id_salt("lang_combo")
                .selected_text(current)
                .width(140.0)
                .show_ui(ui, |ui| {
                    for l in [Lang::System, Lang::Zh, Lang::En] {
                        let text = match l {
                            Lang::System => app.tr("set.language.system"),
                            Lang::Zh => "简体中文".to_string(),
                            Lang::En => "English".to_string(),
                        };
                        ui.selectable_value(&mut app.settings.language, l, text);
                    }
                });
        });
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(app.tr("set.font_size")).size(12.5));
            ui.add(
                egui::Slider::new(&mut app.settings.ui_font_size, 12.0..=18.0)
                    .step_by(0.5)
                    .fixed_decimals(1)
                    .show_value(true),
            );
        });
    });

    ui.add_space(12.0);

    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("set.group.safety"), "");
        let dry = app.tr("sched.dry_run");
        ui.checkbox(&mut app.settings.shutdown_dry_run, dry);
        ui.label(
            RichText::new(app.tr("sched.dry_run.hint"))
                .size(11.5)
                .color(p.muted),
        );
    });

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        if theme::primary_button(ui, app.tr("sched.save")).clicked() {
            app.save_settings();
        }
    });
}

pub fn about_tab(ui: &mut egui::Ui, app: &mut App) {
    let p = palette(ui.ctx());
    let source = app.settings.update_source.clone();
    theme::page_header(ui, &app.tr("tab.about"), &app.tr("about.subtitle"));

    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Desktop Utils")
                        .size(18.0)
                        .strong()
                        .color(p.text),
                );
                ui.label(
                    RichText::new(format!(
                        "{} {} · Rust / egui",
                        app.tr("about.version"),
                        env!("CARGO_PKG_VERSION")
                    ))
                    .size(12.0)
                    .color(p.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if app.update_state.checking {
                    app.tr("about.checking")
                } else {
                    app.tr("about.check")
                };
                if theme::primary_button(ui, &label).clicked() && !app.update_state.checking {
                    app.check_updates();
                }
            });
        });

        ui.add_space(10.0);
        ui.hyperlink_to(
            format!("github.com/{source}"),
            format!("https://github.com/{source}/releases"),
        );

        ui.add_space(12.0);
        if let Some(err) = app.update_state.error.clone() {
            theme::banner(ui, &err, p.danger);
        }
        if let Some(info) = app.update_state.info.clone() {
            if !info.page_url.is_empty() {
                ui.hyperlink_to(
                    RichText::new(app.tr("about.source")).size(12.0),
                    info.page_url.clone(),
                );
                ui.add_space(8.0);
            }
            if info.is_newer {
                theme::banner(ui, app.trf("about.new_version", &[&info.latest]), p.success);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, app.tr("about.download")).clicked() {
                        app.download_update();
                    }
                    if let Some(asset) = info.asset.clone() {
                        ui.label(
                            RichText::new(format!(
                                "{} · {:.1} MB",
                                asset.name,
                                asset.size as f64 / 1_048_576.0
                            ))
                            .size(11.5)
                            .color(p.muted),
                        );
                    }
                });
                if !info.notes.is_empty() {
                    ui.add_space(10.0);
                    ScrollArea::vertical()
                        .max_height(200.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(info.notes.clone())
                                    .monospace()
                                    .size(11.5)
                                    .color(p.muted),
                            );
                        });
                }
            } else {
                ui.label(
                    RichText::new(app.tr("about.up_to_date"))
                        .size(12.5)
                        .color(p.success),
                );
            }
        }
        if let Some(path) = app.update_state.downloaded.clone() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(path.display().to_string())
                    .monospace()
                    .size(11.0)
                    .color(p.muted),
            );
        }
    });

    ui.add_space(12.0);
    theme::card(ui, |ui| {
        theme::section_title(ui, &app.tr("about.design"), "");
        ui.label(
            RichText::new(app.tr("about.design.body"))
                .size(12.0)
                .color(p.muted),
        );
    });
}
