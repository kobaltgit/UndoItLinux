use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;

const GITHUB_API_URL: &str = "https://api.github.com/repos/kobaltgit/UndoItLinux/releases/latest";
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const COOLDOWN_SECONDS: u64 = 3600; // 1 hour
const WEEKLY_CHECK_SECONDS: u64 = 7 * 24 * 3600; // 7 days

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub appimage_url: Option<String>,
    pub rpm_url: Option<String>,
    pub deb_url: Option<String>,
    pub portable_url: Option<String>,
    pub is_running_appimage: bool,
    pub release_notes: String,
    pub published_at: String,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: Option<String>,
    browser_download_url: Option<String>,
}

#[derive(Deserialize)]
struct GitHubReleaseResponse {
    tag_name: Option<String>,
    html_url: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    assets: Option<Vec<GitHubAsset>>,
}

pub fn is_version_newer(latest: &str, current: &str) -> bool {
    fn parse_version(v: &str) -> Vec<u32> {
        let clean = v.trim().trim_start_matches(|c| c == 'v' || c == 'V');
        let parts: Vec<&str> = clean.split('-').next().unwrap_or(clean).split('.').collect();
        parts.into_iter().filter_map(|p| p.parse::<u32>().ok()).collect()
    }

    let lat_parts = parse_version(latest);
    let cur_parts = parse_version(current);
    let max_len = lat_parts.len().max(cur_parts.len());

    for i in 0..max_len {
        let lat = lat_parts.get(i).copied().unwrap_or(0);
        let cur = cur_parts.get(i).copied().unwrap_or(0);
        if lat > cur {
            return true;
        } else if lat < cur {
            return false;
        }
    }
    false
}

fn get_current_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn is_running_appimage() -> bool {
    std::env::var("APPIMAGE")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

pub fn query_github_latest_release() -> Result<UpdateCheckResult, String> {
    let output = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "10",
            "-H",
            "User-Agent: UndoItLinux-App",
            "-H",
            "Accept: application/vnd.github+json",
            GITHUB_API_URL,
        ])
        .output()
        .map_err(|e| format!("Не удалось запустить curl: {}", e))?;

    if !output.status.success() {
        return Err("Ошибка при подключении к GitHub API".into());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let release: GitHubReleaseResponse = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("Ошибка разбора ответа GitHub: {}", e))?;

    let latest_tag = release.tag_name.unwrap_or_default();
    let release_url = release
        .html_url
        .unwrap_or_else(|| "https://github.com/kobaltgit/UndoItLinux/releases".into());
    let release_notes = release.body.unwrap_or_default();
    let published_at = release.published_at.unwrap_or_default();

    let mut appimage_url = None;
    let mut rpm_url = None;
    let mut deb_url = None;
    let mut portable_url = None;

    if let Some(assets) = release.assets {
        for asset in assets {
            if let (Some(name), Some(url)) = (asset.name, asset.browser_download_url) {
                let lower = name.to_lowercase();
                if lower.ends_with(".appimage") {
                    appimage_url = Some(url);
                } else if lower.ends_with(".rpm") {
                    rpm_url = Some(url);
                } else if lower.ends_with(".deb") {
                    deb_url = Some(url);
                } else if lower.ends_with(".tar.gz") {
                    portable_url = Some(url);
                }
            }
        }
    }

    let has_update = is_version_newer(&latest_tag, CURRENT_VERSION);

    Ok(UpdateCheckResult {
        has_update,
        current_version: CURRENT_VERSION.to_string(),
        latest_version: latest_tag,
        release_url,
        appimage_url,
        rpm_url,
        deb_url,
        portable_url,
        is_running_appimage: is_running_appimage(),
        release_notes,
        published_at,
    })
}

pub fn check_updates_with_cooldown(app: &AppHandle, force: bool) -> Result<UpdateCheckResult, String> {
    let state = app.state::<AppState>();
    let mut settings = state.db.get_settings().unwrap_or_default();
    let now = get_current_timestamp();

    if !force {
        if !settings.auto_check_updates {
            return Err("Автопроверка отключена".into());
        }
        if now.saturating_sub(settings.last_update_check_time) < COOLDOWN_SECONDS {
            return Err("Cooldown".into());
        }
    }

    let result = query_github_latest_release()?;
    settings.last_update_check_time = now;
    let _ = state.db.save_settings(&settings);

    if result.has_update {
        let _ = app.emit("update-available", &result);
    }

    Ok(result)
}

pub fn download_and_apply_update(
    app: &AppHandle,
    url: &str,
    kind: &str,
) -> Result<String, String> {
    if kind == "appimage-self" {
        if let Ok(appimage_path_str) = std::env::var("APPIMAGE") {
            let current_appimage = PathBuf::from(&appimage_path_str);
            if current_appimage.exists() {
                let tmp_path = PathBuf::from(format!("{}.update.tmp", appimage_path_str));
                let status = Command::new("curl")
                    .args(["-fsSL", "-L", "--max-time", "120", "-o"])
                    .arg(&tmp_path)
                    .arg(url)
                    .status()
                    .map_err(|e| format!("Ошибка загрузки: {}", e))?;

                if !status.success() {
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err("Не удалось скачать обновление AppImage".into());
                }

                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mut perms = std::fs::metadata(&tmp_path)
                        .map_err(|e| e.to_string())?
                        .permissions();
                    perms.set_mode(0o755);
                    std::fs::set_permissions(&tmp_path, perms).map_err(|e| e.to_string())?;
                }

                std::fs::rename(&tmp_path, &current_appimage)
                    .map_err(|e| format!("Не удалось заменить AppImage: {}", e))?;

                let _ = Command::new(&current_appimage).spawn();
                app.exit(0);
                return Ok("Обновление установлено, перезапуск...".into());
            }
        }
    }

    // Fallback or installer/portable download -> ~/Downloads/<filename>
    let downloads_dir = directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::temp_dir());
    let _ = std::fs::create_dir_all(&downloads_dir);

    let filename = url
        .split('/')
        .last()
        .filter(|s| !s.is_empty())
        .unwrap_or("UndoItLinux-update");
    let dest_path = downloads_dir.join(filename);

    let status = Command::new("curl")
        .args(["-fsSL", "-L", "--max-time", "120", "-o"])
        .arg(&dest_path)
        .arg(url)
        .status()
        .map_err(|e| format!("Ошибка загрузки: {}", e))?;

    if !status.success() {
        return Err("Не удалось скачать файл обновления".into());
    }

    #[cfg(unix)]
    if filename.to_lowercase().ends_with(".appimage") {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&dest_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(&dest_path, perms);
        }
    }

    let _ = Command::new("xdg-open").arg(&downloads_dir).spawn();
    Ok(dest_path.to_string_lossy().to_string())
}

pub fn start_background_updater(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(6));
        if let Ok(res) = check_updates_with_cooldown(&app, false) {
            if res.has_update {
                let _ = Command::new("notify-send")
                    .args([
                        "UndoItLinux",
                        &format!("Доступно обновление {} (текущая v{})", res.latest_version, res.current_version),
                    ])
                    .spawn();
            }
        }

        loop {
            std::thread::sleep(std::time::Duration::from_secs(WEEKLY_CHECK_SECONDS));
            if let Ok(res) = check_updates_with_cooldown(&app, false) {
                if res.has_update {
                    let _ = Command::new("notify-send")
                        .args([
                            "UndoItLinux",
                            &format!("Доступно обновление {}", res.latest_version),
                        ])
                        .spawn();
                }
            }
        }
    });
}
