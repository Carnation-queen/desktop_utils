//! 开机自启。
//!
//! - macOS：`~/Library/LaunchAgents/com.changcun.desktop_utils.plist`
//! - Windows：`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`（走 reg.exe）
//! - Linux：`~/.config/autostart/desktop_utils.desktop`
//!
//! 每次启用都会重写一遍，保证指向当前可执行文件的位置。

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub const LABEL: &str = "com.changcun.desktop_utils";

fn plist_dir() -> Result<PathBuf> {
    let home = dirs::home_dir().context("找不到用户主目录")?;
    Ok(home.join("Library").join("LaunchAgents"))
}

pub fn plist_path() -> Result<PathBuf> {
    Ok(plist_dir()?.join(format!("{LABEL}.plist")))
}

/// 生成 LaunchAgent 内容（纯函数，便于测试）。
pub fn plist_content(exe: &Path) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#,
        exe = exe.display()
    )
}

pub fn is_enabled() -> bool {
    plist_path().map(|p| p.exists()).unwrap_or(false)
}

#[cfg(target_os = "macos")]
pub fn set_enabled(enable: bool) -> Result<()> {
    use std::process::Command;
    let path = plist_path()?;
    if enable {
        let exe = std::env::current_exe().context("取不到当前可执行文件路径")?;
        std::fs::create_dir_all(plist_dir()?)?;
        std::fs::write(&path, plist_content(&exe))
            .with_context(|| format!("写入 {} 失败", path.display()))?;
        // 旧版 load，最稳；失败不算致命（登录时仍会加载）
        let _ = Command::new("launchctl").arg("unload").arg(&path).status();
        let _ = Command::new("launchctl").arg("load").arg("-w").arg(&path).status();
    } else {
        if path.exists() {
            let _ = Command::new("launchctl").arg("unload").arg(&path).status();
            std::fs::remove_file(&path)
                .with_context(|| format!("删除 {} 失败", path.display()))?;
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn set_enabled(enable: bool) -> Result<()> {
    use std::process::Command;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    if enable {
        let exe = std::env::current_exe()?;
        let status = Command::new("reg")
            .args(["add", key, "/v", "desktop_utils", "/t", "REG_SZ", "/d"])
            .arg(exe.display().to_string())
            .arg("/f")
            .status()?;
        if !status.success() {
            anyhow::bail!("reg add 失败");
        }
    } else {
        let _ = Command::new("reg")
            .args(["delete", key, "/v", "desktop_utils", "/f"])
            .status();
    }
    Ok(())
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
fn desktop_entry_path() -> Result<PathBuf> {
    let home = dirs::home_dir().context("找不到用户主目录")?;
    Ok(home.join(".config").join("autostart").join("desktop_utils.desktop"))
}

#[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
pub fn set_enabled(enable: bool) -> Result<()> {
    let path = desktop_entry_path()?;
    if enable {
        let exe = std::env::current_exe()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let content = format!(
            "[Desktop Entry]\nType=Application\nName=Desktop Utils\nExec={}\nX-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&path, content)?;
    } else if path.exists() {
        std::fs::remove_file(&path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_contains_exe_path() {
        let p = plist_content(Path::new("/Applications/desktop_utils.app/Contents/MacOS/desktop_utils"));
        assert!(p.contains(LABEL));
        assert!(p.contains("/Applications/desktop_utils.app/Contents/MacOS/desktop_utils"));
        assert!(p.contains("<key>RunAtLoad</key>"));
        assert!(p.contains("<true/>"));
    }
}
