use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

const REPO_API_LATEST: &str = "https://api.github.com/repos/KdirG/Serna/releases/latest";
const ALLOWED_DOWNLOAD_PREFIX: &str = "https://github.com/KdirG/Serna/releases/download/";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub release_notes: String,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let base = cleaned.split('-').next().unwrap_or(cleaned);
    let mut parts = base.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

pub fn validate_installer_asset(download_url: &str, asset_name: &str) -> Result<String, String> {
    if !download_url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("Blocked untrusted update download URL".to_string());
    }
    if download_url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Malformed update download URL".to_string());
    }
    let safe_name = asset_name.trim();
    if safe_name.is_empty()
        || safe_name.contains('/')
        || safe_name.contains('\\')
        || safe_name.contains("..")
        || !safe_name.to_ascii_lowercase().ends_with(".exe")
    {
        return Err("Invalid Windows installer filename".to_string());
    }
    Ok(safe_name.to_string())
}

fn fetch_latest_release_json() -> Result<String, String> {
    let mut cmd = Command::new("curl.exe");
    cmd.args([
        "-fsSL",
        "--max-time",
        "12",
        "-H",
        "Accept: application/vnd.github+json",
        "-H",
        "User-Agent: Serna-Browser-Updater",
        REPO_API_LATEST,
    ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("Failed to invoke curl.exe: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Update check failed: {}", stderr.trim()));
    }
    String::from_utf8(out.stdout).map_err(|e| format!("Invalid UTF-8 response: {}", e))
}

#[tauri::command]
pub async fn check_for_update() -> Result<UpdateInfo, String> {
    tokio::task::spawn_blocking(|| {
        let raw = fetch_latest_release_json()?;
        let release: GitHubRelease =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid release metadata: {}", e))?;

        let latest_clean = release
            .tag_name
            .trim()
            .trim_start_matches('v')
            .trim_start_matches('V')
            .to_string();

        let update_available = is_newer_version(CURRENT_VERSION, &latest_clean);

        // Prefer NSIS *-setup.exe installer for seamless in-place update
        let installer = release
            .assets
            .iter()
            .find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.ends_with("-setup.exe")
                    && a.browser_download_url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
            })
            .or_else(|| {
                release.assets.iter().find(|a| {
                    let lower = a.name.to_ascii_lowercase();
                    lower.ends_with(".exe")
                        && a.browser_download_url.starts_with(ALLOWED_DOWNLOAD_PREFIX)
                })
            });

        let notes = release
            .body
            .lines()
            .take(8)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();

        Ok(UpdateInfo {
            current_version: CURRENT_VERSION.to_string(),
            latest_version: latest_clean,
            update_available,
            release_url: release.html_url,
            download_url: installer.map(|a| a.browser_download_url.clone()),
            asset_name: installer.map(|a| a.name.clone()),
            release_notes: notes,
        })
    })
    .await
    .map_err(|e| format!("Update check task failed: {}", e))?
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
) -> Result<(), String> {
    let safe_name = validate_installer_asset(&download_url, &asset_name)?;
    let _ = app.emit("update-status", "downloading");

    let target_path: PathBuf = std::env::temp_dir()
        .join("SernaBrowserUpdate")
        .join(&safe_name);

    let dl_url = download_url.clone();
    let dl_path = target_path.clone();

    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if let Some(parent) = dl_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to prepare temp update directory: {}", e))?;
        }
        let mut cmd = Command::new("curl.exe");
        cmd.args([
            "-fsSL",
            "--max-time",
            "300",
            "-H",
            "User-Agent: Serna-Browser-Updater",
            "-o",
            dl_path.to_str().ok_or("Invalid temp path")?,
            &dl_url,
        ]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd
            .output()
            .map_err(|e| format!("Failed to download installer: {}", e))?;
        if !out.status.success() {
            let _ = std::fs::remove_file(&dl_path);
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!("Installer download failed: {}", stderr.trim()));
        }
        let meta = std::fs::metadata(&dl_path)
            .map_err(|e| format!("Downloaded installer missing: {}", e))?;
        if meta.len() < 1_000_000 {
            let _ = std::fs::remove_file(&dl_path);
            return Err("Downloaded file is too small to be a valid installer".to_string());
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Download task failed: {}", e))??;

    let _ = app.emit("update-status", "launching");

    Command::new(&target_path)
        .spawn()
        .map_err(|e| format!("Failed to launch installer: {}", e))?;

    // Exit current browser instance so the NSIS installer can overwrite files cleanly
    app.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert!(is_newer_version("0.1.2", "0.1.3"));
        assert!(is_newer_version("0.1.2", "v0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.2", "0.1.2"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }

    #[test]
    fn validates_github_installer_urls_strictly() {
        assert!(validate_installer_asset(
            "https://github.com/KdirG/Serna/releases/download/v0.2.0/Serna%20Browser_0.2.0_x64-setup.exe",
            "Serna Browser_0.2.0_x64-setup.exe"
        )
        .is_ok());
        assert!(validate_installer_asset(
            "https://evil.example/setup.exe",
            "setup.exe"
        )
        .is_err());
        assert!(validate_installer_asset(
            "https://github.com/KdirG/Serna/releases/download/v0.2.0/setup.exe",
            "..\\evil.exe"
        )
        .is_err());
    }
}
