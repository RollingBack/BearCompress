use std::env;
use winreg::enums::*;
use winreg::RegKey;

pub fn register_context_menu() -> Result<(), String> {
    let exe_path = env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe_path.to_str().ok_or("Invalid path")?.to_string();

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let classes: RegKey = hkcu
        .open_subkey_with_flags("Software\\Classes", KEY_ALL_ACCESS)
        .map_err(|e| e.to_string())?;

    // 1. File Context Menu
    let (file_shell, _) = classes
        .create_subkey("*\\shell\\BearCompress")
        .map_err(|e| e.to_string())?;
    let label: String = "使用 BearCompress 压缩/解压".to_string();
    file_shell
        .set_value("", &label)
        .map_err(|e| e.to_string())?;
    file_shell
        .set_value("Icon", &exe_str)
        .map_err(|e| e.to_string())?;

    let (file_cmd, _) = file_shell
        .create_subkey("command")
        .map_err(|e| e.to_string())?;
    let cmd_str = format!("\"{}\" \"%1\"", exe_str);
    file_cmd
        .set_value("", &cmd_str)
        .map_err(|e| e.to_string())?;

    // 2. Directory Context Menu
    let (dir_shell, _) = classes
        .create_subkey("Directory\\shell\\BearCompress")
        .map_err(|e| e.to_string())?;
    dir_shell.set_value("", &label).map_err(|e| e.to_string())?;
    dir_shell
        .set_value("Icon", &exe_str)
        .map_err(|e| e.to_string())?;

    let (dir_cmd, _) = dir_shell
        .create_subkey("command")
        .map_err(|e| e.to_string())?;
    dir_cmd.set_value("", &cmd_str).map_err(|e| e.to_string())?;

    Ok(())
}

pub fn register_file_associations() -> Result<(), String> {
    let exe_path = env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe_path.to_str().ok_or("Invalid path")?.to_string();

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let classes: RegKey = hkcu
        .open_subkey_with_flags("Software\\Classes", KEY_ALL_ACCESS)
        .map_err(|e| e.to_string())?;

    let formats = vec![".7z", ".zip", ".tar", ".gz", ".xz"];
    let app_id: String = "BearCompress.Archive".to_string();

    for ext in formats {
        let (ext_key, _) = classes.create_subkey(ext).map_err(|e| e.to_string())?;
        ext_key.set_value("", &app_id).map_err(|e| e.to_string())?;
    }

    // Create App Type
    let (app_key, _) = classes.create_subkey(&app_id).map_err(|e| e.to_string())?;
    let app_desc: String = "BearCompress 压缩/解压文件".to_string();
    app_key
        .set_value("", &app_desc)
        .map_err(|e| e.to_string())?;

    let (shell_open, _) = app_key
        .create_subkey("shell\\open\\command")
        .map_err(|e| e.to_string())?;
    let open_cmd = format!("\"{}\" \"%1\"", exe_str);
    shell_open
        .set_value("", &open_cmd)
        .map_err(|e| e.to_string())?;

    let (icon_key, _) = app_key
        .create_subkey("DefaultIcon")
        .map_err(|e| e.to_string())?;
    let icon_val = format!("\"{}\",0", exe_str);
    icon_key
        .set_value("", &icon_val)
        .map_err(|e| e.to_string())?;

    Ok(())
}
