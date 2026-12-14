//! 独立的小说阅读器窗口（deferred viewport）：书库 + 分页阅读 + 章节目录。

use crate::app::{OpenBook, ReaderState};
use crate::i18n::Messages;
use crate::service::novel;
use crate::service::settings::fmt_ms;
use crate::theme::{self, palette};
use crate::db::Db;
use egui::{RichText, ViewportBuilder, ViewportId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub fn show(
    ctx: &egui::Context,
    db: Db,
    messages: Messages,
    state: Arc<Mutex<ReaderState>>,
    open: Arc<AtomicBool>,
) {
    let m = messages.clone();
    let open2 = open.clone();
    ctx.show_viewport_deferred(
        ViewportId::from_hash_of("novel_reader"),
        ViewportBuilder::default()
            .with_title(messages.tr("novel.title"))
            .with_inner_size([900.0, 700.0])
            .with_min_inner_size([560.0, 420.0]),
        move |ui, _class| {
            draw(ui, &db, &m, &state);
            let ctx = ui.ctx();
            if ctx.input(|i| i.viewport().close_requested())
                || ctx.input(|i| i.key_pressed(egui::Key::Escape) && !ctx.egui_wants_keyboard_input())
            {
                if let Ok(s) = state.lock()
                    && let Some(b) = &s.book
                {
                    let _ = novel::save_progress(&db, b.id, b.start_char as i64);
                }
                open2.store(false, Ordering::Relaxed);
            }
        },
    );
}

/// 供 eframe 视口和无头截图共用。
pub fn draw(ui: &mut egui::Ui, db: &Db, m: &Messages, state: &Arc<Mutex<ReaderState>>) {
    let Ok(mut s) = state.lock() else { return };
    let p = palette(ui.ctx());

    // 整体铺一层页面底色
    let page_bg = egui::Frame::new()
        .fill(p.bg)
        .inner_margin(egui::Margin::symmetric(18, 14));
    page_bg.show(ui, |ui| {
        if s.book.is_none() {
            library(ui, db, m, &mut s);
            return;
        }

        if !header(ui, db, m, &mut s) {
            return; // 已退出阅读
        }

        let page_chars = s.page_chars.max(100);
        let mut nav = Nav::default();

        egui::Panel::bottom("reader_footer")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(0, 10)),
            )
            .show(ui, |ui| footer(ui, db, &mut s, page_chars, m, &mut nav));

        egui::CentralPanel::no_frame().show(ui, |ui| body(ui, &mut s, page_chars, m, &nav));
    });
}

/// 顶部工具条；返回 false 表示用户点了"关闭"（回到书库）。
fn header(ui: &mut egui::Ui, db: &Db, m: &Messages, s: &mut ReaderState) -> bool {
    let p = palette(ui.ctx());
    let (title, id) = {
        let b = s.book.as_ref().unwrap();
        (b.title.clone(), b.id)
    };
    let mut close = false;

    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(16.0).strong().color(p.text));
        ui.add_space(6.0);
        theme::pill(ui, m.tr("novel.reading"), p.accent);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::ghost_button(ui, m.tr("novel.close")).clicked() {
                close = true;
            }
            if theme::ghost_button(ui, m.tr("novel.contents")).clicked() {
                s.show_toc = !s.show_toc;
            }
            if theme::ghost_button(ui, m.tr("novel.font_inc")).clicked() {
                s.font_size = (s.font_size + 1.0).min(30.0);
            }
            if theme::ghost_button(ui, m.tr("novel.font_dec")).clicked() {
                s.font_size = (s.font_size - 1.0).max(12.0);
            }
        });
    });
    ui.add_space(8.0);

    if close {
        if let Some(b) = s.book.as_ref() {
            let _ = novel::save_progress(db, b.id, b.start_char as i64);
        }
        s.book = None;
        return false;
    }
    let _ = id;
    true
}

fn body(ui: &mut egui::Ui, s: &mut ReaderState, page_chars: usize, m: &Messages, nav: &Nav) {
    let p = palette(ui.ctx());
    ui.horizontal_top(|ui| {
        if s.show_toc {
            let chapters = s.book.as_ref().map(|b| b.chapters.clone()).unwrap_or_default();
            egui::Frame::new()
                .fill(p.card)
                .stroke(egui::Stroke::new(1.0, p.border))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(10, 10))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                    ui.set_width(176.0);
                    ui.set_min_height(ui.available_height());
                    ui.label(
                        RichText::new(m.tr("novel.contents"))
                            .size(11.5)
                            .color(p.muted),
                    );
                    ui.add_space(6.0);
                    if chapters.is_empty() {
                        ui.label(RichText::new(m.tr("novel.no_chapter")).size(12.0).color(p.muted));
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("toc")
                        .max_height(ui.available_height() - 8.0)
                        .show(ui, |ui| {
                            for ch in &chapters {
                                let current = s
                                    .book
                                    .as_ref()
                                    .map(|b| {
                                        ch.char_offset <= b.start_char as i64
                                            && b.start_char < (ch.char_offset as usize + 8000)
                                    })
                                    .unwrap_or(false);
                                let text = RichText::new(&ch.title).size(12.5).color(if current {
                                    p.accent
                                } else {
                                    p.text
                                });
                                if ui.selectable_label(current, text).clicked()
                                    && let Some(b) = s.book.as_mut()
                                {
                                    b.start_char = ch.char_offset.max(0) as usize;
                                }
                            }
                        });
                    });
                });
            ui.add_space(12.0);
        }

        // 正文卡片
        egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0, p.border))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let Some(book) = s.book.as_mut() else { return };
                let page = novel::page_slice(&book.text, book.start_char, page_chars);
                let font = s.font_size;

                egui::ScrollArea::vertical()
                    .id_salt(("body", book.id))
                    .auto_shrink([false, false])
                    .max_height(ui.available_height())
                    .show(ui, |ui| {
                        let mut job = egui::text::LayoutJob::default();
                        job.wrap.max_width = ui.available_width();
                        job.append(
                            &page.text,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(font),
                                line_height: Some(font * 1.85),
                                color: p.text,
                                ..Default::default()
                            },
                        );
                        ui.add(egui::Label::new(job).selectable(true));
                    });
            });
    });
    let _ = nav;
}

#[derive(Default, Clone, Copy)]
struct Nav {
    next: bool,
    prev: bool,
}

fn footer(
    ui: &mut egui::Ui,
    db: &Db,
    s: &mut ReaderState,
    page_chars: usize,
    m: &Messages,
    nav: &mut Nav,
) {
    let p = palette(ui.ctx());
    // 键盘翻页
    let (k_next, k_prev) = ui.ctx().input(|i| {
        (
            i.key_pressed(egui::Key::ArrowRight)
                || i.key_pressed(egui::Key::PageDown)
                || i.key_pressed(egui::Key::Space),
            i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp),
        )
    });
    nav.next = k_next;
    nav.prev = k_prev;

    let Some(book) = s.book.as_mut() else { return };
    let total = book.text.chars().count();
    let page = novel::page_slice(&book.text, book.start_char, page_chars);
    let book_id = book.id;

    let mut go: Option<usize> = None;
    let mut persist: Option<usize> = None;

    ui.add_space(2.0);
    ui.horizontal(|ui| {
        if theme::ghost_button(ui, m.tr("novel.prev")).clicked() || nav.prev {
            go = Some(page.start_char.saturating_sub(page_chars));
        }
        if (theme::ghost_button(ui, m.tr("novel.next")).clicked() || nav.next)
            && page.has_more {
                go = Some(page.end_char);
            }

        ui.add_space(8.0);
        let pages = novel::total_pages(total, page_chars).max(1);
        let cur = page.start_char / page_chars + 1;
        ui.label(
            RichText::new(format!("{cur} / {pages}"))
                .monospace()
                .size(11.5)
                .color(p.muted),
        );

        ui.add_space(10.0);
        let pct = if total == 0 {
            0.0
        } else {
            page.end_char as f32 / total as f32
        };
        ui.add(egui::ProgressBar::new(pct).desired_width(120.0));

    });

    ui.add_space(4.0);
    let mut pos = page.start_char as i64;
    let before = pos;
    ui.add_sized(
        [ui.available_width(), 22.0],
        egui::Slider::new(&mut pos, 0..=(total.saturating_sub(1) as i64)).show_value(false),
    );
    if pos != before {
        go = Some(pos as usize);
    }

    if let Some(g) = go
        && let Some(b) = s.book.as_mut()
    {
        b.start_char = g.min(total.saturating_sub(1));
        persist = Some(b.start_char);
    }
    if let Some(off) = persist {
        let _ = novel::save_progress(db, book_id, off as i64);
    }
}

fn library(ui: &mut egui::Ui, db: &Db, m: &Messages, s: &mut ReaderState) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(m.tr("novel.library"))
                .size(18.0)
                .strong()
                .color(p.text),
        );
        ui.add_space(8.0);
        theme::pill(ui, format!("{} 本", s.books.len()), p.muted);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::primary_button(ui, m.tr("novel.import")).clicked()
                && let Some(paths) = rfd::FileDialog::new()
                    .add_filter("Text", &["txt"])
                    .set_title(m.tr("novel.import"))
                    .pick_files()
            {
                let mut ok = 0;
                for path in paths {
                    if novel::import_txt(db, &path).is_ok() {
                        ok += 1;
                    }
                }
                let _ = ok;
                reload_books(db, s);
            }
        });
    });
    ui.add_space(14.0);

    if s.books.is_empty() {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(m.tr("novel.empty")).color(p.muted));
        });
        return;
    }

    let mut open_book: Option<i64> = None;
    let mut delete_book: Option<i64> = None;
    let mut renamed: Option<(i64, String)> = None;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for b in &s.books {
                let id = b.id;
                let title = b.title.clone();
                let encoding = b.encoding.clone();
                let chars = b.char_count;
                let last = b.last_read_ms;
                let progress = b.progress();

                egui::Frame::new()
                    .fill(p.card)
                    .stroke(egui::Stroke::new(1.0, p.border))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(16, 13))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.allocate_ui_with_layout(
                                egui::Vec2::new(300.0, 22.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new(&title).size(14.0).strong().color(p.text));
                                },
                            );
                            theme::pill(ui, encoding, p.muted);
                            ui.label(
                                RichText::new(m.trf("novel.chars", &[&chars.to_string()]))
                                    .size(11.5)
                                    .color(p.muted),
                            );
                            if let Some(ms) = last {
                                ui.label(RichText::new(fmt_ms(ms)).size(11.5).color(p.muted));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if theme::danger_button(ui, m.tr("common.delete")).clicked() {
                                        delete_book = Some(id);
                                    }
                                    if theme::ghost_button(ui, m.tr("novel.rename")).clicked() {
                                        s.selected = Some(id);
                                        s.rename_buf = title.clone();
                                    }
                                    if theme::primary_button(ui, m.tr("novel.open")).clicked() {
                                        open_book = Some(id);
                                    }
                                },
                            );
                        });

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::ProgressBar::new(progress)
                                    .desired_width(240.0)
                                    .corner_radius(egui::CornerRadius::same(4)),
                            );
                            ui.label(
                                RichText::new(format!("{:.0}%", progress * 100.0))
                                    .size(11.0)
                                    .color(p.muted),
                            );
                        });

                        if s.selected == Some(id) {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut s.rename_buf)
                                        .desired_width(240.0)
                                        .hint_text(m.tr("novel.rename")),
                                );
                                if theme::primary_button(ui, m.tr("common.ok")).clicked() {
                                    renamed = Some((id, s.rename_buf.clone()));
                                }
                            });
                        }
                    });
                ui.add_space(10.0);
            }
        });

    if let Some((id, title)) = renamed {
        let _ = novel::rename(db, id, &title);
        s.selected = None;
        reload_books(db, s);
    }
    if let Some(id) = delete_book {
        let _ = novel::delete(db, id);
        reload_books(db, s);
    }
    if let Some(id) = open_book {
        open_book_now(db, s, id);
    }
}

fn reload_books(db: &Db, s: &mut ReaderState) {
    if let Ok(books) = novel::list(db) {
        s.books = books;
    }
}

fn open_book_now(db: &Db, s: &mut ReaderState, id: i64) {
    let Ok(text) = novel::content(db, id) else { return };
    let Ok(Some(n)) = novel::get(db, id) else { return };
    let chapters = novel::chapters(db, id).unwrap_or_default();
    s.book = Some(OpenBook {
        id: n.id,
        title: n.title.clone(),
        text: Arc::new(text),
        chapters,
        start_char: n.char_offset.max(0) as usize,
    });
}
