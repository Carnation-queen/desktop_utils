//! 检查更新：读 GitHub Releases API，比较 tag 版本，下载资产到本地。

use crate::model::version_is_newer;
use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

const UA: &str = concat!("desktop_utils/", env!("CARGO_PKG_VERSION"), " (macOS; Rust rewrite)");

#[derive(Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub is_newer: bool,
    pub notes: String,
    pub page_url: String,
    pub asset: Option<Asset>,
}

fn http_get_json(url: &str) -> Result<Release> {
    let resp = ureq::get(url)
        .header("User-Agent", UA)
        .header("Accept", "application/vnd.github+json")
        .config()
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .call()
        .with_context(|| format!("请求失败: {url}"))?;
    let mut body = resp.into_body();
    let text = body.read_to_string().context("读取响应失败")?;
    serde_json::from_str::<Release>(&text)
        .with_context(|| format!("解析 GitHub Release 失败: {}", text.chars().take(200).collect::<String>()))
}

fn pick_asset(assets: &[Asset], os: &str, arch: &str) -> Option<Asset> {
    let prefer: Vec<String> = match os {
        "macos" => vec![
            format!("macos-{arch}"),
            "macos".into(),
            "darwin".into(),
            ".dmg".into(),
            ".app".into(),
        ],
        "windows" => vec![".exe".into(), ".msi".into(), "windows".into()],
        _ => vec![".appimage".into(), ".deb".into(), ".tar.gz".into()],
    };
    for needle in prefer {
        if let Some(a) = assets
            .iter()
            .find(|a| a.name.to_lowercase().contains(&needle.to_lowercase()))
        {
            return Some(a.clone());
        }
    }
    None
}

pub fn check(source: &str, current: &str) -> Result<UpdateInfo> {
    let source = source.trim().trim_matches('/');
    if !source.contains('/') {
        bail!("更新源格式应为 owner/repo，当前是 `{source}`");
    }
    let url = format!("https://api.github.com/repos/{source}/releases/latest");
    let release = http_get_json(&url)?;
    let latest = release.tag_name.trim().to_string();
    if latest.is_empty() {
        return Err(anyhow!("Release 里没有 tag_name"));
    }
    let is_newer = version_is_newer(&latest, current).unwrap_or(false);
    let asset = pick_asset(&release.assets, std::env::consts::OS, std::env::consts::ARCH);
    Ok(UpdateInfo {
        current: current.to_string(),
        latest,
        is_newer,
        notes: release.body.unwrap_or_default(),
        page_url: if release.html_url.is_empty() {
            format!("https://github.com/{source}/releases")
        } else {
            release.html_url
        },
        asset,
    })
}

/// 下载到 `~/.desktop_utils/updates/<文件名>`。
pub fn download(asset: &Asset) -> Result<PathBuf> {
    let dir = crate::db::data_dir()?.join("updates");
    std::fs::create_dir_all(&dir)?;
    let name = Path::new(&asset.name)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "update.bin".to_string());
    let dest = dir.join(name);

    let resp = ureq::get(&asset.browser_download_url)
        .header("User-Agent", UA)
        .config()
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .call()
        .with_context(|| format!("下载失败: {}", asset.browser_download_url))?;
    let mut reader = resp.into_body().into_reader();
    let mut file = std::fs::File::create(&dest)
        .with_context(|| format!("无法写入 {}", dest.display()))?;
    std::io::copy(&mut reader, &mut file)?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_macos_asset() {
        let assets = vec![
            Asset {
                name: "desktop_utils-1.0.5.exe".into(),
                browser_download_url: "https://x/exe".into(),
                size: 1,
            },
            Asset {
                name: "desktop_utils-1.0.5-macos-aarch64.dmg".into(),
                browser_download_url: "https://x/dmg".into(),
                size: 1,
            },
        ];
        let a = pick_asset(&assets, "macos", "aarch64").unwrap();
        assert_eq!(a.name, "desktop_utils-1.0.5-macos-aarch64.dmg");
        let w = pick_asset(&assets, "windows", "x86_64").unwrap();
        assert!(w.name.ends_with(".exe"));
    }

    #[test]
    fn rejects_bad_source() {
        assert!(check("no-slash", "1.0.0").is_err());
    }
}
