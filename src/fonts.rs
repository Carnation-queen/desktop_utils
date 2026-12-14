//! 中文字体加载。
//!
//! egui 自带的 `default_fonts` 只有 Ubuntu-Light / NotoEmoji / Hack，**没有中文字形**，
//! 不挂载系统字体时所有汉字都会渲染成方框。这里在启动时把系统里的中文字体
//! 追加为 `Proportional` / `Monospace` 的**兜底字体**（拉丁字符仍用 egui 默认字体，
//! 汉字回退到系统字体），并返回是否成功。

use std::sync::Arc;

/// 按优先级排列的候选字体（.ttc 需要指定 face index）。
const CANDIDATES: &[(&str, u32)] = &[
    ("/System/Library/Fonts/PingFang.ttc", 0),
    ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
    ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
    ("/System/Library/Fonts/STHeiti Light.ttc", 0),
    ("/System/Library/Fonts/Supplemental/Songti.ttc", 0),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
    ("/System/Library/Fonts/Supplemental/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ("C:/Windows/Fonts/msyh.ttc", 0),
    ("C:/Windows/Fonts/simhei.ttf", 0),
];

/// 找到第一个存在且能读到的候选字体。
pub fn find_cjk_font() -> Option<(Vec<u8>, u32)> {
    for (path, index) in CANDIDATES {
        if let Ok(bytes) = std::fs::read(path)
            && !bytes.is_empty()
        {
            return Some((bytes, *index));
        }
    }
    None
}

/// 把中文兜底字体装进上下文；找不到字体时返回 false（界面仍可运行，但汉字会缺字）。
pub fn install(ctx: &egui::Context) -> bool {
    let Some((bytes, index)) = find_cjk_font() else {
        return false;
    };
    let mut fonts = egui::FontDefinitions::default();
    let data = egui::FontData::from_blob(Arc::new(bytes), index);
    fonts.font_data.insert("cjk".to_owned(), Arc::new(data));

    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("cjk".to_owned());
    }
    ctx.set_fonts(fonts);
    true
}
