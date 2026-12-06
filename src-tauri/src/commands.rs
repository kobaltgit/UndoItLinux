use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tauri::{Emitter, State};

use crate::db::{AppSettings, Database, FileVersion, StorageStats, TrackedFile, WatchedFolder};
use crate::storage::{DiffResult, Storage};
use crate::watcher::WatcherManager;

pub struct AppState {
    pub db: Arc<Database>,
    pub storage: Arc<Storage>,
    pub watcher: Arc<WatcherManager>,
}

#[tauri::command]
pub fn get_tracked_files(state: State<AppState>) -> Result<Vec<TrackedFile>, String> {
    state.db.get_tracked_files().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_tracked_file(file_id: i64, state: State<AppState>, app: tauri::AppHandle) -> Result<(), String> {
    state.db.delete_tracked_file(file_id).map_err(|e| e.to_string())?;

    if let Ok(active_hashes) = state.db.get_all_active_hashes() {
        let _ = state.storage.prune_unreferenced_objects(&active_hashes);
    }

    crate::update_tray_state(&app, "normal");
    Ok(())
}

#[tauri::command]
pub fn get_versions(file_id: i64, state: State<AppState>) -> Result<Vec<FileVersion>, String> {
    state.db.get_versions_for_file(file_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_version_text(hash: String, state: State<AppState>) -> Result<String, String> {
    let bytes = state.storage.read_version_bytes(&hash).map_err(|e| e.to_string())?;
    if let Some(docx_txt) = crate::storage::extract_docx_text(&bytes) {
        return Ok(docx_txt);
    }
    state.storage.read_version_text(&hash).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_version_diff(
    version_id: i64,
    compare_with_current: bool,
    state: State<AppState>,
) -> Result<DiffResult, String> {
    let (version, original_path) = match state.db.get_version_by_id(version_id).map_err(|e| e.to_string())? {
        Some(res) => res,
        None => return Err("Version not found".into()),
    };

    if crate::storage::is_visual_document_path(&original_path) {
        return Ok(DiffResult {
            lines: Vec::new(),
            additions: 0,
            deletions: 0,
            is_binary: true,
        });
    }

    let version_bytes = state.storage.read_version_bytes(&version.hash).map_err(|e| e.to_string())?;
    let is_docx = crate::storage::is_docx_path(&original_path) || version_bytes.starts_with(b"PK\x03\x04");

    let version_text = if is_docx {
        match crate::storage::extract_docx_text(&version_bytes) {
            Some(t) => t,
            None => {
                return Ok(DiffResult {
                    lines: Vec::new(),
                    additions: 0,
                    deletions: 0,
                    is_binary: true,
                });
            }
        }
    } else if crate::storage::is_binary_buffer(&version_bytes) {
        return Ok(DiffResult {
            lines: Vec::new(),
            additions: 0,
            deletions: 0,
            is_binary: true,
        });
    } else {
        match String::from_utf8(version_bytes.clone()) {
            Ok(t) => t,
            Err(_) => String::from_utf8_lossy(&version_bytes).to_string(),
        }
    };

    let other_text = if compare_with_current {
        let path = Path::new(&original_path);
        if path.exists() {
            if is_docx {
                if let Ok(cur_bytes) = std::fs::read(path) {
                    crate::storage::extract_docx_text(&cur_bytes).unwrap_or_default()
                } else {
                    String::new()
                }
            } else {
                std::fs::read_to_string(path).unwrap_or_else(|_| String::new())
            }
        } else {
            String::new()
        }
    } else {
        let all_versions = state.db.get_versions_for_file(version.file_id).map_err(|e| e.to_string())?;
        let current_idx = all_versions.iter().position(|v| v.id == version_id);

        if let Some(idx) = current_idx {
            if idx + 1 < all_versions.len() {
                let prev_hash = &all_versions[idx + 1].hash;
                if is_docx {
                    if let Ok(prev_bytes) = state.storage.read_version_bytes(prev_hash) {
                        crate::storage::extract_docx_text(&prev_bytes).unwrap_or_default()
                    } else {
                        String::new()
                    }
                } else {
                    state.storage.read_version_text(prev_hash).unwrap_or_default()
                }
            } else {
                String::new()
            }
        } else {
            String::new()
        }
    };

    let diff = state.storage.compare_diff(&other_text, &version_text);
    Ok(diff)
}

#[tauri::command]
pub fn get_version_data_url(
    hash: String,
    original_path: String,
    state: State<AppState>,
) -> Result<String, String> {
    let ext = Path::new(&original_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");
    state.storage.read_version_data_url(&hash, ext).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_current_file_data_url(path: String) -> Result<Option<String>, String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Ok(None);
    }
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("png");
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    let mime = crate::storage::guess_mime(ext);
    let b64 = crate::storage::to_base64(&bytes);
    Ok(Some(format!("data:{};base64,{}", mime, b64)))
}

#[tauri::command]
pub fn get_prev_version_data_url(
    file_id: i64,
    current_version_id: i64,
    original_path: String,
    state: State<AppState>,
) -> Result<Option<String>, String> {
    let all_versions = state.db.get_versions_for_file(file_id).map_err(|e| e.to_string())?;
    let current_idx = all_versions.iter().position(|v| v.id == current_version_id);
    if let Some(idx) = current_idx {
        if idx + 1 < all_versions.len() {
            let prev_hash = &all_versions[idx + 1].hash;
            let ext = Path::new(&original_path)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("png");
            let data_url = state.storage.read_version_data_url(prev_hash, ext).map_err(|e| e.to_string())?;
            return Ok(Some(data_url));
        }
    }
    Ok(None)
}

fn is_file_locked_error(err: &std::io::Error) -> bool {
    let raw = err.raw_os_error();
    let msg = err.to_string();
    raw == Some(5)
        || raw == Some(32)
        || raw == Some(33)
        || msg.contains("used by another process")
        || msg.contains("Access is denied")
        || msg.contains("Отказано в доступе")
}

#[tauri::command]
pub fn restore_version(version_id: i64, state: State<AppState>) -> Result<(), String> {
    let (version, original_path) = match state.db.get_version_by_id(version_id).map_err(|e| e.to_string())? {
        Some(res) => res,
        None => return Err("Version not found".into()),
    };

    let path = Path::new(&original_path);

    // Safety: take a backup of current file before overwriting
    if path.exists() {
        let _ = state.storage.save_file(path);
    }

    if let Err(e) = state.storage.restore_file(&version.hash, path) {
        if is_file_locked_error(&e) {
            return Err("FILE_LOCKED".into());
        }
        return Err(e.to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn save_version_as(version_id: i64, target_path: String, state: State<AppState>) -> Result<(), String> {
    let (version, _) = match state.db.get_version_by_id(version_id).map_err(|e| e.to_string())? {
        Some(res) => res,
        None => return Err("Version not found".into()),
    };

    let target = Path::new(&target_path);
    if let Err(e) = state.storage.restore_file(&version.hash, target) {
        if is_file_locked_error(&e) {
            return Err("FILE_LOCKED".into());
        }
        return Err(e.to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn get_storage_stats(state: State<AppState>) -> Result<StorageStats, String> {
    state.db.get_storage_stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_watched_folders(state: State<AppState>) -> Result<Vec<WatchedFolder>, String> {
    state.db.get_watched_folders().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_watched_folder(path: String, state: State<AppState>, app: tauri::AppHandle) -> Result<i64, String> {
    let folder_path = PathBuf::from(&path);
    let id = state.db.add_watched_folder(&path).map_err(|e| e.to_string())?;
    state.watcher.add_folder(folder_path);
    crate::update_tray_state(&app, "normal");
    Ok(id)
}

#[tauri::command]
pub fn remove_watched_folder(
    id: i64,
    path: String,
    state: State<AppState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    state.db.remove_watched_folder_and_files(id, &path).map_err(|e| e.to_string())?;
    state.watcher.remove_folder(PathBuf::from(&path));

    if let Ok(active_hashes) = state.db.get_all_active_hashes() {
        let _ = state.storage.prune_unreferenced_objects(&active_hashes);
    }

    crate::update_tray_state(&app, "normal");
    Ok(())
}

#[tauri::command]
pub fn toggle_pause_monitoring(app: tauri::AppHandle, state: State<AppState>) -> Result<bool, String> {
    let is_paused = state.watcher.is_paused();
    let new_paused = !is_paused;
    state.watcher.set_paused(new_paused);
    crate::update_tray_state(&app, "normal");
    let _ = app.emit("monitoring-status-changed", new_paused);
    Ok(new_paused)
}

#[tauri::command]
pub fn get_monitoring_status(state: State<AppState>) -> Result<bool, String> {
    Ok(!state.watcher.is_paused())
}

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Result<AppSettings, String> {
    state.db.get_settings().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_settings(settings: AppSettings, state: State<AppState>, app: tauri::AppHandle) -> Result<(), String> {
    state.db.save_settings(&settings).map_err(|e| e.to_string())?;
    state.watcher.reload();
    crate::update_tray_state(&app, "normal");
    Ok(())
}

fn purge_ignored_files_internal(state: &State<AppState>, app: &tauri::AppHandle) -> Result<usize, String> {
    let settings = state.db.get_settings().unwrap_or_default();
    let files = state.db.get_tracked_files().map_err(|e| e.to_string())?;
    let mut removed = 0usize;

    for f in files {
        let p = Path::new(&f.original_path);
        if crate::watcher::WatcherManager::should_ignore(
            p,
            &settings.ignore_patterns,
            settings.respect_gitignore,
            false,
        ) {
            state.db.delete_tracked_file(f.id).map_err(|e| e.to_string())?;
            removed += 1;
        }
    }

    if removed > 0 {
        if let Ok(active_hashes) = state.db.get_all_active_hashes() {
            let _ = state.storage.prune_unreferenced_objects(&active_hashes);
        }
        crate::update_tray_state(app, "normal");
    }

    Ok(removed)
}

#[tauri::command]
pub fn purge_ignored_files(state: State<AppState>, app: tauri::AppHandle) -> Result<usize, String> {
    state.watcher.reload();
    purge_ignored_files_internal(&state, &app)
}

#[tauri::command]
pub fn add_ignore_pattern(
    pattern: String,
    purge_existing: bool,
    state: State<AppState>,
    app: tauri::AppHandle,
) -> Result<usize, String> {
    let trimmed = pattern.trim().to_string();
    if trimmed.is_empty() {
        return Ok(0);
    }

    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    if !settings.ignore_patterns.iter().any(|p| p == &trimmed) {
        settings.ignore_patterns.push(trimmed);
        state.db.save_settings(&settings).map_err(|e| e.to_string())?;
    }
    state.watcher.reload();

    if purge_existing {
        purge_ignored_files_internal(&state, &app)
    } else {
        Ok(0)
    }
}

#[tauri::command]
pub fn import_gitignore_patterns(
    folder_path: String,
    purge_existing: bool,
    state: State<AppState>,
    app: tauri::AppHandle,
) -> Result<serde_json::Value, String> {
    let gi_path = Path::new(&folder_path).join(".gitignore");
    if !gi_path.is_file() {
        return Err("Файл .gitignore в этой папке не найден".into());
    }

    let content = std::fs::read_to_string(&gi_path).map_err(|e| e.to_string())?;
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    let mut added = 0usize;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let clean = trimmed.trim_end_matches('/').to_string();
        if clean.is_empty() {
            continue;
        }
        if !settings.ignore_patterns.iter().any(|p| p == &clean || p == trimmed) {
            settings.ignore_patterns.push(trimmed.to_string());
            added += 1;
        }
    }

    if added > 0 {
        state.db.save_settings(&settings).map_err(|e| e.to_string())?;
        state.watcher.reload();
    }

    let removed = if purge_existing {
        purge_ignored_files_internal(&state, &app)?
    } else {
        0
    };

    Ok(serde_json::json!({
        "added": added,
        "removed_files": removed
    }))
}

#[derive(serde::Serialize)]
pub struct GitignoreGroup {
    pub source: String,
    pub rules: Vec<String>,
}

#[tauri::command]
pub fn get_active_gitignore_rules(state: State<AppState>) -> Result<Vec<GitignoreGroup>, String> {
    let settings = state.db.get_settings().unwrap_or_default();
    if !settings.respect_gitignore {
        return Ok(Vec::new());
    }

    let folders = state.db.get_watched_folders().map_err(|e| e.to_string())?;
    let mut groups = Vec::new();
    let mut seen_files = std::collections::HashSet::new();

    for folder in folders {
        let root = Path::new(&folder.path);
        if !root.exists() {
            continue;
        }
        let walker = walkdir::WalkDir::new(root).into_iter().filter_entry(|e| {
            if e.file_type().is_dir() {
                let name = e.file_name().to_string_lossy();
                !matches!(
                    name.as_ref(),
                    ".git" | "node_modules" | "target" | "__pycache__" | ".venv" | ".svelte-kit"
                )
            } else {
                true
            }
        });

        for entry in walker.filter_map(|e| e.ok()) {
            if entry.file_type().is_file() && entry.file_name() == ".gitignore" {
                let p = entry.path().to_path_buf();
                if !seen_files.insert(p.clone()) {
                    continue;
                }
                if let Ok(content) = std::fs::read_to_string(&p) {
                    let rules: Vec<String> = content
                        .lines()
                        .map(|l| l.trim())
                        .filter(|l| !l.is_empty() && !l.starts_with('#'))
                        .map(|l| l.to_string())
                        .collect();
                    if !rules.is_empty() {
                        groups.push(GitignoreGroup {
                            source: p.to_string_lossy().to_string(),
                            rules,
                        });
                    }
                }
            }
        }
    }

    Ok(groups)
}

#[tauri::command]
pub async fn check_for_updates(
    app: tauri::AppHandle,
    force: bool,
) -> Result<crate::updater::UpdateCheckResult, String> {
    tauri::async_runtime::spawn_blocking(move || crate::updater::check_updates_with_cooldown(&app, force))
        .await
        .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn download_and_apply_update(
    app: tauri::AppHandle,
    url: String,
    kind: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || crate::updater::download_and_apply_update(&app, &url, &kind))
        .await
        .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub fn set_language(lang: String, state: State<AppState>, app: tauri::AppHandle) -> Result<(), String> {
    let mut settings = state.db.get_settings().map_err(|e| e.to_string())?;
    settings.language = lang;
    state.db.save_settings(&settings).map_err(|e| e.to_string())?;
    crate::update_tray_state(&app, "normal");
    Ok(())
}

#[tauri::command]
pub fn prune_storage(state: State<AppState>, app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let settings = state.db.get_settings().unwrap_or_default();
    let deleted_versions = state
        .db
        .prune_old_versions(settings.retention_days, settings.max_versions_per_file)
        .map_err(|e| e.to_string())?;

    let active_hashes = state.db.get_all_active_hashes().map_err(|e| e.to_string())?;
    let deleted_objects = state
        .storage
        .prune_unreferenced_objects(&active_hashes)
        .map_err(|e| e.to_string())?;

    crate::update_tray_state(&app, "normal");

    Ok(serde_json::json!({
        "deleted_versions": deleted_versions,
        "deleted_objects": deleted_objects
    }))
}

#[tauri::command]
pub fn open_in_explorer(path: String) -> Result<(), String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err("Файл или папка не существует".into());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut clean = path.replace('/', "\\");
        if clean.starts_with(r"\\?\") {
            clean = clean[4..].to_string();
        }

        let mut cmd = Command::new("explorer.exe");
        if p.is_dir() {
            cmd.raw_arg(format!("\"{}\"", clean));
        } else {
            cmd.raw_arg(format!("/select,\"{}\"", clean));
        }
        cmd.spawn().map_err(|e| e.to_string())?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let file_uri = format!("file://{}", path);
        let dbus_res = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.FileManager1",
                "--object-path",
                "/org/freedesktop/FileManager1",
                "--method",
                "org.freedesktop.FileManager1.ShowItems",
                &format!("['{}']", file_uri.replace('\'', "%27")),
                "",
            ])
            .spawn();

        if dbus_res.is_err() {
            let target = if p.is_dir() {
                p
            } else {
                p.parent().unwrap_or(p)
            };
            let _ = Command::new("xdg-open").arg(target).spawn();
        }
    }

    Ok(())
}

#[tauri::command]
pub fn get_explorer_context_menu_status() -> Result<bool, String> {
    Ok(crate::explorer_integration::is_context_menu_enabled())
}

#[tauri::command]
pub fn set_explorer_context_menu(enabled: bool) -> Result<bool, String> {
    crate::explorer_integration::set_context_menu_enabled(enabled)?;
    Ok(enabled)
}

#[tauri::command]
pub fn get_version_raw_bytes(hash: String, state: State<AppState>) -> Result<Vec<u8>, String> {
    state.storage.read_version_bytes(&hash).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_current_file_raw_bytes(path: String) -> Result<Option<Vec<u8>>, String> {
    let p = Path::new(&path);
    if !p.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
    Ok(Some(bytes))
}

#[tauri::command]
pub fn open_version_in_external_app(
    version_id: i64,
    open_current_if_latest: Option<bool>,
    state: State<AppState>,
) -> Result<serde_json::Value, String> {
    let (version, original_path) = match state.db.get_version_by_id(version_id).map_err(|e| e.to_string())? {
        Some(res) => res,
        None => return Err("Версия не найдена".into()),
    };

    let p = Path::new(&original_path);
    let is_latest = match state.db.get_last_version_hash(version.file_id) {
        Ok(Some(last_hash)) => last_hash == version.hash,
        _ => false,
    };

    let should_open_real_file = open_current_if_latest.unwrap_or(false) && is_latest && p.exists();

    let (target_path_str, is_working_file) = if should_open_real_file {
        (original_path, true)
    } else {
        let filename = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document");

        let temp_path = state
            .storage
            .export_version_to_temp(&version.hash, filename)
            .map_err(|e| e.to_string())?;

        (temp_path.to_string_lossy().to_string(), false)
    };

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        Command::new("cmd")
            .raw_arg(format!("/c start \"\" \"{}\"", target_path_str))
            .spawn()
            .map_err(|e| format!("Не удалось открыть внешнее приложение: {}", e))?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(&target_path_str)
            .spawn()
            .map_err(|e| format!("Не удалось открыть внешнее приложение: {}", e))?;
    }

    Ok(serde_json::json!({
        "path": target_path_str,
        "is_working_file": is_working_file
    }))
}

#[cfg(not(target_os = "windows"))]
fn configure_clean_linux_env(cmd: &mut Command) {
    for var in [
        "LD_LIBRARY_PATH",
        "LD_PRELOAD",
        "GIO_MODULE_DIR",
        "GDK_PIXBUF_MODULE_FILE",
        "GDK_PIXBUF_MODULEDIR",
        "GTK_PATH",
        "GTK_EXE_PREFIX",
        "GTK_IM_MODULE_FILE",
        "GSETTINGS_SCHEMA_DIR",
        "QT_PLUGIN_PATH",
        "QML2_IMPORT_PATH",
        "GST_PLUGIN_PATH",
        "GST_PLUGIN_SYSTEM_PATH",
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
    ] {
        cmd.env_remove(var);
    }

    let appdir = std::env::var("APPDIR").ok().filter(|v| !v.is_empty());
    for list_var in ["PATH", "XDG_DATA_DIRS"] {
        if let Ok(val) = std::env::var(list_var) {
            let cleaned: Vec<&str> = val
                .split(':')
                .filter(|seg| {
                    if seg.is_empty() || seg.starts_with("/tmp/.mount_") {
                        return false;
                    }
                    if let Some(ref dir) = appdir {
                        if seg.starts_with(dir.as_str()) {
                            return false;
                        }
                    }
                    true
                })
                .collect();
            if !cleaned.is_empty() {
                cmd.env(list_var, cleaned.join(":"));
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn try_launch_linux_url(bin: &str, args: &[&str]) -> Result<(), String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::Duration;

    let mut cmd = Command::new(bin);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    configure_clean_linux_env(&mut cmd);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{}: {}", bin, e))?;

    for _ in 0..20 {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let mut err_buf = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err_buf);
                }
                let err_msg = err_buf.trim();
                return Err(if err_msg.is_empty() {
                    format!("{} exited with {}", bin, status)
                } else {
                    format!("{} exited with {}: {}", bin, status, err_msg)
                });
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("{} wait error: {}", bin, e)),
        }
    }

    // Still running after 1s (e.g. launcher exec'd browser directly)
    Ok(())
}

#[tauri::command]
pub async fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim().to_string();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("Недопустимый URL: разрешены только http:// и https://".into());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        Command::new("cmd")
            .raw_arg(format!("/c start \"\" \"{}\"", trimmed))
            .spawn()
            .map_err(|e| format!("Не удалось открыть ссылку: {}", e))?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let candidates: [(&str, Vec<&str>); 4] = [
                ("gio", vec!["open", &trimmed]),
                ("xdg-open", vec![&trimmed]),
                ("kde-open", vec![&trimmed]),
                ("kioclient", vec!["exec", &trimmed]),
            ];
            let mut errors = Vec::new();
            for (bin, args) in &candidates {
                match try_launch_linux_url(bin, args) {
                    Ok(()) => return Ok(()),
                    Err(e) => errors.push(e),
                }
            }
            Err(format!("Не удалось открыть ссылку: {}", errors.join("; ")))
        })
        .await
        .map_err(|e| format!("Не удалось открыть ссылку: {}", e))?
    }
}

