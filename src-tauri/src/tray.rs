use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, Runtime};

pub const TRAY_ID: &str = "main-tray";

pub struct TrayController;

impl TrayController {
    pub fn setup<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
        use tauri::menu::{Menu, MenuItem};
        use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

        let show = MenuItem::with_id(app, "tray_show", "显示 BearCompress", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, "tray_quit", "退出", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&show, &quit])?;

        let mut builder = TrayIconBuilder::with_id(TRAY_ID).menu(&menu);
        if let Some(icon) = app.default_window_icon() {
            builder = builder.icon(icon.clone());
        }

        builder
            .tooltip("BearCompress")
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id.as_ref() {
                "tray_show" => show_main_window(app),
                "tray_quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main_window(tray.app_handle());
                }
            })
            .build(app)?;

        Ok(())
    }

    pub fn set_tooltip<R: Runtime>(app: &AppHandle<R>, text: &str) {
        if let Some(tray) = app.tray_by_id(TRAY_ID) {
            let _ = tray.set_tooltip(Some(text));
        }
    }

    pub fn reset_tooltip<R: Runtime>(app: &AppHandle<R>) {
        Self::set_tooltip(app, "BearCompress");
    }

    /// 任务进行中时隐藏到托盘而非退出
    pub fn hide_window_to_tray<R: Runtime>(
        app: &AppHandle<R>,
        operation_active: &AtomicBool,
    ) -> bool {
        if !operation_active.load(Ordering::Relaxed) {
            return false;
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.hide();
            Self::set_tooltip(app, "BearCompress — 任务进行中，点击托盘图标恢复窗口");
            return true;
        }
        false
    }
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
