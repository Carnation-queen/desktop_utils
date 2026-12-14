//! 视觉主题：一套自定义色板 + 圆角 + 间距 + 常用控件封装。
//!
//! egui 默认主题是"开发者调试工具"观感（方块按钮、灰底、无层次），这里统一换成
//! 卡片式布局：浅色/深色两套色板、12px 圆角卡片、细边框、主色按钮。

use egui::{Color32, CornerRadius, Margin, Response, RichText, Stroke, Vec2};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_soft: Color32,
    pub success: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub dark: bool,
}

pub const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(0xF4, 0xF5, 0xF7),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    card_alt: Color32::from_rgb(0xFA, 0xFB, 0xFC),
    border: Color32::from_rgb(0xE1, 0xE4, 0xE9),
    text: Color32::from_rgb(0x1C, 0x20, 0x26),
    muted: Color32::from_rgb(0x6B, 0x72, 0x80),
    accent: Color32::from_rgb(0x2F, 0x6B, 0xED),
    accent_hover: Color32::from_rgb(0x1E, 0x5B, 0xDD),
    accent_soft: Color32::from_rgb(0xE4, 0xEC, 0xFD),
    success: Color32::from_rgb(0x15, 0x9A, 0x5B),
    warn: Color32::from_rgb(0xB4, 0x6A, 0x00),
    danger: Color32::from_rgb(0xC0, 0x39, 0x39),
    dark: false,
};

pub const DARK: Palette = Palette {
    bg: Color32::from_rgb(0x16, 0x18, 0x1B),
    card: Color32::from_rgb(0x1F, 0x22, 0x26),
    card_alt: Color32::from_rgb(0x24, 0x28, 0x2D),
    border: Color32::from_rgb(0x31, 0x36, 0x3C),
    text: Color32::from_rgb(0xE8, 0xEA, 0xED),
    muted: Color32::from_rgb(0x9A, 0xA1, 0xAB),
    accent: Color32::from_rgb(0x64, 0x9C, 0xFB),
    accent_hover: Color32::from_rgb(0x84, 0xB2, 0xFF),
    accent_soft: Color32::from_rgb(0x25, 0x32, 0x48),
    success: Color32::from_rgb(0x4A, 0xC3, 0x80),
    warn: Color32::from_rgb(0xE0, 0xA1, 0x3A),
    danger: Color32::from_rgb(0xE0, 0x6B, 0x6B),
    dark: true,
};

/// 当前上下文用的色板（跟随系统深浅色）。
pub fn palette(ctx: &egui::Context) -> Palette {
    if ctx.global_style().visuals.dark_mode {
        DARK
    } else {
        LIGHT
    }
}

pub fn install(ctx: &egui::Context) {
    ctx.options_mut(|o| {
        o.theme_preference = egui::ThemePreference::System;
        o.zoom_with_keyboard = false;
    });

    ctx.all_styles_mut(|style| {
        let p = if style.visuals.dark_mode { DARK } else { LIGHT };

        style.spacing.item_spacing = Vec2::new(10.0, 8.0);
        style.spacing.button_padding = Vec2::new(14.0, 7.0);
        style.spacing.menu_margin = Margin::same(8);
        style.spacing.interact_size.y = 28.0;

        let mut v = style.visuals.clone();
        v = apply_palette(v, p);
        style.visuals = v;

        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::proportional(21.0),
        );
        style.text_styles.insert(
            egui::TextStyle::Body,
            egui::FontId::proportional(13.5),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            egui::FontId::proportional(13.5),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            egui::FontId::proportional(12.0),
        );
    });
}

fn apply_palette(mut v: egui::Visuals, p: Palette) -> egui::Visuals {
    v.dark_mode = p.dark;
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = if p.dark { Color32::from_rgb(0x12, 0x14, 0x17) } else { Color32::from_rgb(0xFF, 0xFF, 0xFF) };
    v.faint_bg_color = p.card_alt;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 26 }),
    };
    v.popup_shadow = v.window_shadow;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.override_text_color = Some(p.text);

    let r = CornerRadius::same(8);
    let w = &mut v.widgets;

    w.noninteractive.bg_fill = p.card;
    w.noninteractive.weak_bg_fill = p.card;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    w.noninteractive.corner_radius = CornerRadius::same(10);

    w.inactive.bg_fill = if p.dark { p.card_alt } else { Color32::from_rgb(0xEE, 0xF0, 0xF4) };
    w.inactive.weak_bg_fill = w.inactive.bg_fill;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border);
    w.inactive.fg_stroke = Stroke::new(1.0, p.text);
    w.inactive.corner_radius = r;

    w.hovered.bg_fill = if p.dark { p.card_alt } else { Color32::from_rgb(0xE7, 0xEA, 0xEF) };
    w.hovered.weak_bg_fill = w.hovered.bg_fill;
    w.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    w.hovered.fg_stroke = Stroke::new(1.0, p.text);
    w.hovered.corner_radius = r;

    w.active.bg_fill = p.accent_soft;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0, p.accent);
    w.active.fg_stroke = Stroke::new(1.5, if p.dark { p.accent } else { p.accent_hover });
    w.active.corner_radius = r;

    w.open.bg_fill = w.inactive.bg_fill;
    w.open.weak_bg_fill = w.inactive.bg_fill;
    w.open.bg_stroke = Stroke::new(1.0, p.border);
    w.open.fg_stroke = w.inactive.fg_stroke;
    w.open.corner_radius = r;

    v
}

// ---------------------------------------------------------------- 组件封装

/// 卡片容器：白底 + 细边框 + 12 圆角 + 内边距。
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = palette(ui.ctx());
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// 页面标题 + 说明。
pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    let p = palette(ui.ctx());
    ui.label(
        RichText::new(title)
            .size(24.0)
            .strong()
            .color(p.text),
    );
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new(subtitle).size(12.5).color(p.muted));
    }
    ui.add_space(12.0);
}

/// 卡片内的小标题。
pub fn section_title(ui: &mut egui::Ui, title: &str, hint: &str) {
    let p = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(14.5).strong().color(p.text));
        if !hint.is_empty() {
            ui.label(RichText::new(hint).size(12.0).color(p.muted));
        }
    });
    ui.add_space(8.0);
}

/// 主按钮（实心主色）。
pub fn primary_button(ui: &mut egui::Ui, text: impl AsRef<str>) -> Response {
    let p = palette(ui.ctx());
    let btn = egui::Button::new(RichText::new(text.as_ref()).color(Color32::WHITE).strong())
        .fill(p.accent)
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn)
}

/// 次要按钮（描边）。
pub fn ghost_button(ui: &mut egui::Ui, text: impl AsRef<str>) -> Response {
    let p = palette(ui.ctx());
    let btn = egui::Button::new(RichText::new(text.as_ref()).color(p.text))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn)
}

/// 危险操作按钮。
pub fn danger_button(ui: &mut egui::Ui, text: impl AsRef<str>) -> Response {
    let p = palette(ui.ctx());
    let btn = egui::Button::new(RichText::new(text.as_ref()).color(p.danger))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, p.danger))
        .corner_radius(CornerRadius::same(8))
        .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn)
}

/// 状态胶囊。
pub fn pill(ui: &mut egui::Ui, text: impl AsRef<str>, color: Color32) {
    let p = palette(ui.ctx());
    let bg = if p.dark {
        color.gamma_multiply(0.28)
    } else {
        color.gamma_multiply(0.16)
    };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(u8::MAX))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text.as_ref()).size(11.5).color(color).strong());
        });
}

/// 提示条（信息/警告共用）。
pub fn banner(ui: &mut egui::Ui, text: impl AsRef<str>, color: Color32) {
    let p = palette(ui.ctx());
    let bg = if p.dark {
        color.gamma_multiply(0.20)
    } else {
        color.gamma_multiply(0.10)
    };
    egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text.as_ref()).size(12.5).color(color));
        });
}

/// 键值行（左标签右值，两列对齐），用于信息面板。
pub fn kv_row(ui: &mut egui::Ui, label: &str, value: &str) {
    let p = palette(ui.ctx());
    egui::Grid::new(format!("kv-{label}-{value}"))
        .num_columns(2)
        .min_col_width(72.0)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(12.5).color(p.muted));
            ui.label(RichText::new(value).size(12.5).color(p.text));
            ui.end_row();
        });
}

/// 侧边栏导航项：整行可点，选中时浅主色底 + 左侧 3px 主色条。
pub fn nav_item(ui: &mut egui::Ui, label: &str, active: bool) -> Response {
    let p = palette(ui.ctx());
    let height = 34.0;
    let width = ui.available_width();
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());

    let hovered = response.hovered();
    let bg = if active {
        p.accent_soft
    } else if hovered {
        if p.dark {
            p.card_alt
        } else {
            Color32::from_rgb(0xF0, 0xF2, 0xF6)
        }
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    if active {
        let bar = egui::Rect::from_min_size(
            rect.left_top() + Vec2::new(2.0, 8.0),
            Vec2::new(3.0, height - 16.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), p.accent);
    }
    painter.text(
        rect.left_center() + Vec2::new(16.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.5).clone(),
        if active { p.accent } else { p.text },
    );
    response
}

pub fn hairline(ui: &mut egui::Ui) {
    let p = palette(ui.ctx());
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 1.0),
        egui::Sense::hover(),
    );
    ui.painter()
        .rect_filled(rect, CornerRadius::ZERO, p.border);
    ui.add_space(6.0);
}
