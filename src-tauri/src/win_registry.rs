use std::env;
use winreg::enums::*;
use winreg::RegKey;

const APP_ID: &str = "BearCompress.Archive";
const CONTEXT_MENU_KEY: &str = "*\\shell\\BearCompress";
const DIR_CONTEXT_MENU_KEY: &str = "Directory\\shell\\BearCompress";
const MENU_LABEL: &str = "使用 BearCompress 压缩/解压";

const ARCHIVE_EXTENSIONS: &[&str] = &[".7z", ".zip", ".tar", ".gz", ".xz", ".zst", ".tar.zst"];

fn classes_key() -> Result<RegKey, String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags("Software\\Classes", KEY_ALL_ACCESS)
        .map_err(|e| e.to_string())
}

fn current_exe_str() -> Result<String, String> {
    let exe_path = env::current_exe().map_err(|e| e.to_string())?;
    exe_path
        .to_str()
        .ok_or_else(|| "Invalid executable path".to_string())
        .map(str::to_string)
}

pub fn register_context_menu() -> Result<(), String> {
    let exe_str = current_exe_str()?;
    let classes = classes_key()?;

    let (file_shell, _) = classes
        .create_subkey(CONTEXT_MENU_KEY)
        .map_err(|e| e.to_string())?;
    file_shell
        .set_value("", &MENU_LABEL.to_string())
        .map_err(|e| e.to_string())?;
    file_shell
        .set_value("Icon", &exe_str)
        .map_err(|e| e.to_string())?;

    let (file_cmd, _) = file_shell
        .create_subkey("command")
        .map_err(|e| e.to_string())?;
    file_cmd
        .set_value("", &format!("\"{exe_str}\" \"%1\""))
        .map_err(|e| e.to_string())?;

    let (dir_shell, _) = classes
        .create_subkey(DIR_CONTEXT_MENU_KEY)
        .map_err(|e| e.to_string())?;
    dir_shell
        .set_value("", &MENU_LABEL.to_string())
        .map_err(|e| e.to_string())?;
    dir_shell
        .set_value("Icon", &exe_str)
        .map_err(|e| e.to_string())?;

    let (dir_cmd, _) = dir_shell
        .create_subkey("command")
        .map_err(|e| e.to_string())?;
    dir_cmd
        .set_value("", &format!("\"{exe_str}\" \"%1\""))
        .map_err(|e| e.to_string())?;

    Ok(())
}

pub fn register_file_associations() -> Result<(), String> {
    let exe_str = current_exe_str()?;
    let classes = classes_key()?;
    let app_id = APP_ID.to_string();

    for ext in ARCHIVE_EXTENSIONS {
        let (ext_key, _) = classes.create_subkey(*ext).map_err(|e| e.to_string())?;
        ext_key
            .set_value("", &app_id)
            .map_err(|e| e.to_string())?;
    }

    let (app_key, _) = classes.create_subkey(&app_id).map_err(|e| e.to_string())?;
    app_key
        .set_value("", &"BearCompress 压缩/解压文件".to_string())
        .map_err(|e| e.to_string())?;

    let (shell_open, _) = app_key
        .create_subkey("shell\\open\\command")
        .map_err(|e| e.to_string())?;
    shell_open
        .set_value("", &format!("\"{exe_str}\" \"%1\""))
        .map_err(|e| e.to_string())?;

    let (icon_key, _) = app_key
        .create_subkey("DefaultIcon")
        .map_err(|e| e.to_string())?;
    icon_key
        .set_value("", &format!("\"{exe_str}\",0"))
        .map_err(|e| e.to_string())?;

    Ok(())
}

pub fn unregister_context_menu() -> Result<(), String> {
    let classes = classes_key()?;
    let _ = classes.delete_subkey_all(CONTEXT_MENU_KEY);
    let _ = classes.delete_subkey_all(DIR_CONTEXT_MENU_KEY);
    Ok(())
}

pub fn unregister_file_associations() -> Result<(), String> {
    let classes = classes_key()?;

    for ext in ARCHIVE_EXTENSIONS {
        if let Ok(ext_key) = classes.open_subkey(*ext) {
            if ext_key.get_value::<String, _>("").ok().as_deref() == Some(APP_ID) {
                let _ = classes.delete_subkey_all(ext);
            }
        }
    }

    let _ = classes.delete_subkey_all(APP_ID);
    Ok(())
}

/// 取消右键菜单与文件关联（卸载或设置页「取消注册」时调用）
pub fn unregister_shell_integration() -> Result<(), String> {
    unregister_context_menu()?;
    unregister_file_associations()?;
    Ok(())
}
