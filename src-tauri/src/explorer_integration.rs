#[cfg(target_os = "windows")]
use std::fs;
#[cfg(target_os = "windows")]
use std::path::PathBuf;
#[cfg(target_os = "windows")]
use winreg::enums::*;
#[cfg(target_os = "windows")]
use winreg::RegKey;

#[cfg(target_os = "windows")]
const UNDOIT_ICO_BYTES: &[u8] = include_bytes!("../icons/icon.ico");

#[cfg(target_os = "windows")]
fn ensure_app_icon_file() -> Result<PathBuf, String> {
    let base_dir = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    let undoit_dir = base_dir.join("Undoit");
    let _ = fs::create_dir_all(&undoit_dir);
    let ico_path = undoit_dir.join("undoit.ico");

    let write_needed = match fs::metadata(&ico_path) {
        Ok(m) => m.len() != UNDOIT_ICO_BYTES.len() as u64,
        Err(_) => true,
    };

    if write_needed {
        fs::write(&ico_path, UNDOIT_ICO_BYTES).map_err(|e| e.to_string())?;
    }

    Ok(ico_path)
}

#[cfg(target_os = "windows")]
fn notify_shell_change() {
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(w_event_id: i32, u_flags: u32, dw_item1: *const std::ffi::c_void, dw_item2: *const std::ffi::c_void);
    }
    const SHCNE_ASSOCCHANGED: i32 = 0x08000000;
    const SHCNF_IDLIST: u32 = 0x0000;
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
    }
}

#[cfg(not(target_os = "windows"))]
fn get_dolphin_service_menu_path() -> Option<std::path::PathBuf> {
    directories::BaseDirs::new().map(|b| {
        b.data_local_dir()
            .join("kio")
            .join("servicemenus")
            .join("undoit-linux.desktop")
    })
}

#[cfg(not(target_os = "windows"))]
fn resolve_linux_exec_path() -> Result<String, String> {
    if let Ok(appimage_path) = std::env::var("APPIMAGE") {
        if !appimage_path.trim().is_empty() {
            return Ok(appimage_path);
        }
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.to_string_lossy().to_string())
}

pub fn is_context_menu_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        hkcu.open_subkey(r"Software\Classes\*\shell\Undoit").is_ok()
    }
    #[cfg(not(target_os = "windows"))]
    {
        get_dolphin_service_menu_path()
            .map(|p| p.exists())
            .unwrap_or(false)
    }
}

pub fn set_context_menu_enabled(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let exe_path = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe_str = exe_path.to_string_lossy().to_string();
        let ico_path = ensure_app_icon_file()?;
        let ico_str = ico_path.to_string_lossy().to_string();

        let targets = [
            r"Software\Classes\*\shell\Undoit",
            r"Software\Classes\Directory\shell\Undoit",
            r"Software\Classes\Directory\Background\shell\Undoit",
        ];

        if enabled {
            for target in &targets {
                let (key, _) = hkcu.create_subkey(target).map_err(|e| e.to_string())?;
                key.set_value("", &"История версий Undoit")
                    .map_err(|e| e.to_string())?;
                let _ = key.set_value("Icon", &format!("\"{}\"", ico_str));

                let (cmd_key, _) = key.create_subkey("command").map_err(|e| e.to_string())?;
                let cmd_val = if target.contains("Background") {
                    format!("\"{}\" \"%V\"", exe_str)
                } else {
                    format!("\"{}\" \"%1\"", exe_str)
                };
                cmd_key.set_value("", &cmd_val).map_err(|e| e.to_string())?;
            }
        } else {
            for target in &targets {
                let _ = hkcu.delete_subkey_all(target);
            }
        }

        notify_shell_change();
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let desktop_path = get_dolphin_service_menu_path()
            .ok_or_else(|| "Не удалось определить XDG_DATA_HOME".to_string())?;

        if enabled {
            if let Some(parent) = desktop_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let exec_path = resolve_linux_exec_path()?;
            let content = format!(
                "[Desktop Entry]\n\
                 Type=Service\n\
                 MimeType=all/allfiles;inode/directory;\n\
                 Actions=openUndoit;\n\
                 X-KDE-Priority=TopLevel\n\
                 \n\
                 [Desktop Action openUndoit]\n\
                 Name=История версий Undoit\n\
                 Name[en]=Undoit Version History\n\
                 Icon=undoit\n\
                 Exec=\"{}\" \"%f\"\n",
                exec_path.replace('"', "\\\"")
            );
            std::fs::write(&desktop_path, content).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mut perms = std::fs::metadata(&desktop_path)
                    .map_err(|e| e.to_string())?
                    .permissions();
                perms.set_mode(0o755);
                std::fs::set_permissions(&desktop_path, perms).map_err(|e| e.to_string())?;
            }
        } else if desktop_path.exists() {
            std::fs::remove_file(&desktop_path).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
