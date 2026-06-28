use tauri::{window::ProgressBarState, AppHandle, Emitter, Manager, Window};

use bearcompress_core::{Progress, ProgressReporter};

use crate::tray::TrayController;

/// 将核心库进度桥接到 Tauri 窗口事件、任务栏进度条与托盘 tooltip
pub struct TauriProgress {
    window: Window,
    app: AppHandle,
}

impl TauriProgress {
    pub fn new(window: &Window) -> Self {
        Self {
            window: window.clone(),
            app: window.app_handle().clone(),
        }
    }
}

impl ProgressReporter for TauriProgress {
    fn report(&mut self, progress: Progress) {
        if progress.total > 0 {
            let _ = self.window.set_progress_bar(ProgressBarState {
                progress: Some(progress.percentage as u64),
                status: if progress.is_indeterminate {
                    Some(tauri::window::ProgressBarStatus::Indeterminate)
                } else {
                    None
                },
            });
        }

        let tooltip = if progress.is_indeterminate {
                    format!("BearCompress — {}", progress.message.key)
                } else {
                    format!(
                        "BearCompress — {:.0}% {}",
                        progress.percentage, progress.message.key
                    )
                };
        TrayController::set_tooltip(&self.app, &tooltip);

        let _ = self.window.emit(
            "progress",
            ProgressPayload {
                current: progress.current,
                total: progress.total,
                message: progress.message.key.to_string(),
                                message_key: Some(progress.message.key.to_string()),
                                message_params: Some(progress.message.params.clone()),
                percentage: progress.percentage,
                is_indeterminate: progress.is_indeterminate,
            },
        );
    }
}

pub fn clear_task_progress(window: &Window, app: &AppHandle) {
    let _ = window.set_progress_bar(ProgressBarState {
        progress: None,
        status: None,
    });
    TrayController::reset_tooltip(app);
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProgressPayload {
    pub current: usize,
    pub total: usize,
    pub message: String,
    pub message_key: Option<String>,
    pub message_params: Option<Vec<String>>,
    pub percentage: f32,
    pub is_indeterminate: bool,
}
