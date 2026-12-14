//! 程序化的图标（不依赖外部图片资源）。
//!
//! 画一个圆环 + 中间一条竖线 = "电源"符号，托盘和窗口共用。

pub fn rgba(size: u32) -> Vec<u8> {
    let mut buf = vec![0u8; (size * size * 4) as usize];
    let c = size as f32 / 2.0;
    let outer = c * 0.86;
    let inner = c * 0.58;
    let bg = (30, 90, 170, 255);
    let fg = (255, 255, 255, 255);

    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let d = (dx * dx + dy * dy).sqrt();

            // 圆底
            let mut px = if d <= c - 1.0 { bg } else { (0, 0, 0, 0) };

            // 电源图形：竖线 + 开口圆环
            let bar = dx.abs() <= c * 0.10 && dy < -c * 0.10 && dy > -outer * 1.02;
            let in_ring = d >= inner * 0.80 && d <= outer * 0.80;
            let top_gap = dy < -c * 0.42 && dx.abs() < c * 0.30;
            if (bar || (in_ring && !top_gap)) && px.0 != 0 {
                px = fg;
            }
            buf[idx] = px.0;
            buf[idx + 1] = px.1;
            buf[idx + 2] = px.2;
            buf[idx + 3] = px.3;
        }
    }
    buf
}

pub fn egui_icon(size: u32) -> egui::IconData {
    egui::IconData {
        rgba: rgba(size),
        width: size,
        height: size,
    }
}

pub fn tray_icon(size: u32) -> Option<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(rgba(size), size, size).ok()
}
