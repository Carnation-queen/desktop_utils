//! 真正执行关机。macOS 走 `osascript`，失败再回退 `shutdown -h now`。
//!
//! 注意：本模块只在非演练模式下被调用；默认设置里 `shutdown_dry_run = true`。

use anyhow::{bail, Result};

/// 描述当前平台会执行的关机命令（给 UI / 日志用，不执行）。
pub fn plan() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "osascript -e 'tell app \"System Events\" to shut down'  (fallback: shutdown -h now)"
    }
    #[cfg(target_os = "windows")]
    {
        "shutdown /s /f /t 0"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "shutdown -h now  (fallback: systemctl poweroff)"
    }
}

pub fn perform() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        if try_cmd("osascript", &["-e", "tell app \"System Events\" to shut down"]) {
            return Ok(());
        }
        if try_cmd("shutdown", &["-h", "now"]) {
            return Ok(());
        }
        bail!("osascript 与 shutdown 均执行失败（可能需要管理员权限）");
    }
    #[cfg(target_os = "windows")]
    {
        if try_cmd("shutdown", &["/s", "/f", "/t", "0"]) {
            return Ok(());
        }
        bail!("shutdown /s /f /t 0 执行失败");
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if try_cmd("shutdown", &["-h", "now"]) {
            return Ok(());
        }
        if try_cmd("systemctl", &["poweroff"]) {
            return Ok(());
        }
        bail!("shutdown / systemctl poweroff 均执行失败");
    }
}

#[allow(dead_code)]
fn try_cmd(program: &str, args: &[&str]) -> bool {
    match std::process::Command::new(program).args(args).status() {
        Ok(status) => status.success(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_is_non_empty() {
        assert!(!plan().is_empty());
    }
}
