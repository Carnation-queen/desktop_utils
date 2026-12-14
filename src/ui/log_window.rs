//! 隐藏的关机审计日志窗口（主窗口按 F12 才出现）。

use crate::db::Db;
use crate::i18n::Messages;
use crate::model::AuditEntry;
use crate::service::audit;
use crate::theme::{self, palette};
use egui::{RichText, ViewportBuilder, ViewportId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct LogState {
    pub entries: Vec<AuditEntry>,
    pub loaded: bool,
    pub refresh: bool,
}

pub fn show(ctx: &egui::Context, db: Db, messages: Messages, open: Arc<AtomicBool>) {
    let m = messages.clone();
    let open2 = open.clone();
    let state = Arc::new(Mutex::new(LogState::default()));
    ctx.show_viewport_deferred(
        ViewportId::from_hash_of("shutdown_log"),
        ViewportBuilder::default()
            .with_title(messages.tr("log.title"))
            .with_inner_size([900.0, 500.0])
            .with_min_inner_size([560.0, 320.0]),
        move |ui, _class| {
            draw(ui, &db, &m, &state);
            let ctx = ui.ctx();
            if ctx.input(|i| i.key_pressed(egui::Key::F12) || i.key_pressed(egui::Key::Escape))
                || ctx.input(|i| i.viewport().close_requested())
            {
                open2.store(false, Ordering::Relaxed);
            }
        },
    );
}

pub fn draw(ui: &mut egui::Ui, db: &Db, m: &Messages, state: &Arc<Mutex<LogState>>) {
    let p = palette(ui.ctx());
    let Ok(mut st) = state.lock() else { return };

    if !st.loaded || st.refresh {
        st.entries = audit::list(db, 500).unwrap_or_default();
        st.loaded = true;
        st.refresh = false;
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(m.tr("log.title"))
                .size(18.0)
                .strong()
                .color(p.text),
        );
        ui.add_space(8.0);
        theme::pill(ui, format!("{} 条", st.entries.len()), p.muted);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::ghost_button(ui, m.tr("log.clear")).clicked() {
                let _ = audit::clear(db);
                st.entries.clear();
            }
            if theme::ghost_button(ui, m.tr("log.refresh")).clicked() {
                st.refresh = true;
            }
        });
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new(m.tr("log.retention"))
            .size(11.0)
            .color(p.muted),
    );
    ui.add_space(10.0);

    if st.entries.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(m.tr("log.empty")).color(p.muted));
        });
        return;
    }

    theme::card(ui, |ui| {
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, e) in st.entries.iter().enumerate() {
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
                                let (level_color, level_text) = match e.level.as_str() {
                                    "ERROR" => (p.danger, "ERROR"),
                                    "WARN" => (p.warn, "WARN"),
                                    _ => (p.success, "INFO"),
                                };
                                theme::pill(ui, level_text, level_color);
                                ui.label(
                                    RichText::new(&e.local_ts)
                                        .monospace()
                                        .size(11.5)
                                        .color(p.muted),
                                );
                                ui.label(
                                    RichText::new(&e.event)
                                        .monospace()
                                        .size(11.5)
                                        .color(p.text),
                                );
                                if let Some(d) = &e.detail {
                                    ui.label(RichText::new(d).size(11.5).color(p.muted));
                                }
                            });
                        });
                }
            });
    });
}
