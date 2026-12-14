//! 系统托盘 / 菜单栏图标。
//!
//! tray-icon 的事件走两个全局 receiver，这里起一个转发线程换成自己的枚举，
//! UI 每帧 `try_recv` 即可（不阻塞主线程）。

use std::sync::mpsc::{channel, Receiver};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{TrayIcon, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    Novel,
    Exit,
}

pub struct Tray {
    pub rx: Receiver<TrayEvent>,
    _icon: TrayIcon,
    // 保持菜单项存活
    _items: (MenuItem, MenuItem, MenuItem),
}

impl Tray {
    /// 必须在主线程调用（macOS 的 NSStatusBar 要求）。
    pub fn build(tooltip: String) -> Option<Self> {
        let show = MenuItem::new("显示主窗口", true, None);
        let novel = MenuItem::new("小说阅读器", true, None);
        let exit = MenuItem::new("退出", true, None);
        let menu = Menu::new();
        menu.append_items(&[&show, &novel, &exit]).ok()?;

        let icon = crate::icon::tray_icon(32)?;
        #[cfg(target_os = "macos")]
        let builder = tray_icon::TrayIconBuilder::new().with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let builder = tray_icon::TrayIconBuilder::new().with_icon(icon);
        let tray = builder
            .with_menu(Box::new(menu))
            .with_tooltip(tooltip)
            .build()
            .ok()?;

        let (tx, rx) = channel();
        let show_id = show.id().clone();
        let novel_id = novel.id().clone();
        let exit_id = exit.id().clone();
        let tray_id = tray.id().clone();

        std::thread::spawn(move || {
            let menu_rx = MenuEvent::receiver();
            let tray_rx = TrayIconEvent::receiver();
            loop {
                while let Ok(ev) = menu_rx.try_recv() {
                    let mapped = if ev.id == show_id {
                        Some(TrayEvent::Show)
                    } else if ev.id == novel_id {
                        Some(TrayEvent::Novel)
                    } else if ev.id == exit_id {
                        Some(TrayEvent::Exit)
                    } else {
                        None
                    };
                    if let Some(e) = mapped
                        && tx.send(e).is_err() {
                            return;
                        }
                }
                while let Ok(ev) = tray_rx.try_recv() {
                    // 双击托盘 = 显示主窗口
                    if let TrayIconEvent::DoubleClick { id, .. } = ev
                        && id == tray_id && tx.send(TrayEvent::Show).is_err() {
                            return;
                        }
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
        });

        Some(Self {
            rx,
            _icon: tray,
            _items: (show, novel, exit),
        })
    }
}
