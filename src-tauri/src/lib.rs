mod sys_utils;
mod tauri_progress;
mod tray;
mod win_registry;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{Emitter, Manager, State, WindowEvent};

use bearcompress_core::{
    analyze_path as core_analyze_path,
    collect_entries,
    compress as core_compress,
    decompress as core_decompress,
    verify_archive as core_verify_archive,
    detect_archive_type,
    determine_compression_strategy,
    determine_decompression_strategy,
    format_size,
    generate_strategy_report,
    get_hardware_info as core_get_hardware_info,
    resolve_output_path,
    ArchiveFormat,
    CancelToken,
    CompressRequest,
    DecompressRequest,
    FileAnalysis,
    TierPreference,
    VerificationResult,
};
use serde::{Deserialize, Serialize};

use tauri_progress::{clear_task_progress, TauriProgress};
use tray::TrayController;

struct AppState {
    cancel_token: Mutex<Option<CancelToken>>,
    operation_active: AtomicBool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AnalyzeRequest {
    pub path: String,
    pub compression_tier: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AnalyzeResponse {
    pub success: bool,
    pub message: String,
    pub message_key: Option<String>,
    pub message_params: Option<Vec<String>>,
    pub file_info: Option<FileAnalysisInfo>,
    pub hardware_info: Option<HardwareInfoDisplay>,
    pub strategy_report: Option<bearcompress_core::StrategyReport>,
}

#[derive(Debug, Serialize)]
pub struct FileAnalysisInfo {
    pub total_size: u64,
    pub file_count: usize,
    pub dir_count: usize,
    pub is_single_file: bool,
    pub path: String,
    pub formatted_size: String,
    pub is_archive: bool,
    pub archive_type: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HardwareInfoDisplay {
    pub cpu_cores: usize,
    pub p_cores: usize,
    pub e_cores: usize,
    pub cpu_usage: f32,
    pub total_memory_gb: f64,
    pub available_memory_gb: f64,
    pub cores_estimated: bool,
}

#[derive(Debug, Serialize)]
pub struct OperationResponse {
    pub summary: String,
    pub output_path: String,
}

fn tier_from_request(tier: Option<&str>) -> Result<TierPreference, String> {
    TierPreference::try_from_str(tier.unwrap_or("auto"))
        .map_err(|_| "无效的压缩档位，请选择 auto / fast / normal / extreme".to_string())
}

fn hw_display(hw: &bearcompress_core::HardwareInfo) -> HardwareInfoDisplay {
    let logical = hw.cpu_cores;
    let cores_estimated = hw.e_cores == 0 && logical > 0;
    HardwareInfoDisplay {
        cpu_cores: hw.cpu_cores,
        p_cores: hw.p_cores,
        e_cores: hw.e_cores,
        cpu_usage: hw.cpu_usage,
        total_memory_gb: hw.total_memory as f64 / (1024.0 * 1024.0 * 1024.0),
        available_memory_gb: hw.available_memory as f64 / (1024.0 * 1024.0 * 1024.0),
        cores_estimated,
    }
}

fn set_active_cancel(state: &State<'_, AppState>, token: CancelToken) {
    if let Ok(mut guard) = state.cancel_token.lock() {
        *guard = Some(token);
    }
}

fn clear_active_cancel(state: &State<'_, AppState>) {
    if let Ok(mut guard) = state.cancel_token.lock() {
        *guard = None;
    }
}

fn begin_operation(state: &State<'_, AppState>) {
    state
        .operation_active
        .store(true, Ordering::Relaxed);
}

fn end_operation(window: &tauri::Window, state: &State<'_, AppState>) {
    state
        .operation_active
        .store(false, Ordering::Relaxed);
    clear_task_progress(window, window.app_handle());
}

fn take_active_cancel(state: &State<'_, AppState>) -> CancelToken {
    let token = CancelToken::new();
    set_active_cancel(state, token.clone());
    token
}

#[tauri::command]
fn hide_to_tray(state: State<'_, AppState>, window: tauri::Window) -> Result<(), String> {
    if TrayController::hide_window_to_tray(window.app_handle(), &state.operation_active) {
        Ok(())
    } else {
        window.close().map_err(|e| e.to_string())
    }
}

#[tauri::command]
async fn analyze_path(request: AnalyzeRequest) -> Result<AnalyzeResponse, String> {
    let hw_info = core_get_hardware_info();
    let hardware_info_display = hw_display(&hw_info);
    let tier_pref = tier_from_request(request.compression_tier.as_deref())?;
    let path = PathBuf::from(&request.path);

    let file_analysis = match core_analyze_path(&path) {
        Ok(analysis) => analysis,
        Err(e) => {
            return Ok(AnalyzeResponse {
                success: false,
                message: e.to_string(),
                message_key: Some("error.analyze".to_string()),
                message_params: Some(vec![e.to_string()]),
                file_info: None,
                hardware_info: Some(hardware_info_display),
                strategy_report: None,
            });
        }
    };

    let archive_type = detect_archive_type(&path);
    let is_archive = archive_type.is_some();

    let file_info = FileAnalysisInfo {
        total_size: file_analysis.total_size,
        file_count: file_analysis.file_count,
        dir_count: file_analysis.dir_count,
        is_single_file: file_analysis.is_single_file,
        path: file_analysis.path.clone(),
        formatted_size: format_size(file_analysis.total_size),
        is_archive,
        archive_type,
    };

    let strategy_report =
        generate_strategy_report(&file_analysis, &hw_info, !is_archive, tier_pref);

    Ok(AnalyzeResponse {
        success: true,
        message: format!("分析完成: {}", format_size(file_analysis.total_size)),
        message_key: Some("status.analysis_success".to_string()),
        message_params: Some(vec![format_size(file_analysis.total_size)]),
        file_info: Some(file_info),
        hardware_info: Some(hardware_info_display),
        strategy_report: Some(strategy_report),
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CompressRequestPayload {
    pub source_path: String,
    pub output_path: Option<String>,
    pub format: Option<String>,
    pub compression_tier: Option<String>,
}

#[tauri::command]
async fn compress_files(
    window: tauri::Window,
    state: State<'_, AppState>,
    request: CompressRequestPayload,
) -> Result<OperationResponse, String> {
    let source = PathBuf::from(&request.source_path);
    let tier_pref = tier_from_request(request.compression_tier.as_deref())?;
    let cancel = take_active_cancel(&state);
    begin_operation(&state);

    let path_for_analysis = source.clone();
    let handle_file =
        tauri::async_runtime::spawn(async move { core_analyze_path(&path_for_analysis) });
    let handle_hw = tauri::async_runtime::spawn(async move { core_get_hardware_info() });

    let file_analysis: FileAnalysis = handle_file
        .await
        .map_err(|e| format!("后台任务失败 (文件分析): {}", e))?
        .map_err(|e| e.to_string())?;
    let hw_info = handle_hw
        .await
        .map_err(|e| format!("后台任务失败 (硬件检测): {}", e))?;

    let strategy = determine_compression_strategy(&file_analysis, &hw_info, tier_pref);

    let format = request
        .format
        .as_deref()
        .and_then(ArchiveFormat::from_str)
        .unwrap_or(ArchiveFormat::default_format());

    let explicit_output = request.output_path.map(PathBuf::from);
    let output_path = resolve_output_path(&source, explicit_output, true, Some(format))
        .map_err(|e| e.to_string())?;

    let entry_paths = if file_analysis.is_single_file {
        None
    } else {
        Some(collect_entries(&source))
    };

    let compress_request = CompressRequest {
        source,
        output: output_path.clone(),
        format,
        strategy,
        analysis: Some(file_analysis),
        entry_paths,
        cancel: Some(cancel.clone()),
        compute_output_sha256: false,
        crypto: None,
        exclude_junk: false,
    };

    let window_for_task = window.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _priority_guard = sys_utils::PriorityGuard::new();
        let mut reporter = TauriProgress::new(&window_for_task);
        core_compress(compress_request, &mut reporter)
    })
    .await
    .map_err(|e| format!("调度错误: {}", e))?
    .map_err(|e| e.to_string());

    clear_active_cancel(&state);
    end_operation(&window, &state);

    result.map(|r| OperationResponse {
        summary: r.summary(),
        output_path: r.output_path.to_string_lossy().to_string(),
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DecompressRequestPayload {
    pub source_path: String,
    pub output_path: Option<String>,
}

#[tauri::command]
async fn decompress_files(
    window: tauri::Window,
    state: State<'_, AppState>,
    request: DecompressRequestPayload,
) -> Result<OperationResponse, String> {
    let source = PathBuf::from(&request.source_path);

    if detect_archive_type(&source).is_none() {
        return Err("不支持的压缩文件格式".to_string());
    }

    let cancel = take_active_cancel(&state);
    begin_operation(&state);

    let path_for_analysis = source.clone();
    let handle_file =
        tauri::async_runtime::spawn(async move { core_analyze_path(&path_for_analysis) });
    let handle_hw = tauri::async_runtime::spawn(async move { core_get_hardware_info() });

    let file_analysis = handle_file
        .await
        .map_err(|e| format!("后台任务失败 (文件分析): {}", e))?
        .map_err(|e| e.to_string())?;
    let hw_info = handle_hw
        .await
        .map_err(|e| format!("后台任务失败 (硬件检测): {}", e))?;

    let strategy = determine_decompression_strategy(&file_analysis, &hw_info);

    let explicit_output = request.output_path.map(PathBuf::from);
    let output_path = resolve_output_path(&source, explicit_output, false, None)
        .map_err(|e| e.to_string())?;

    let decompress_request = DecompressRequest {
        source,
        output: output_path.clone(),
        strategy,
        cancel: Some(cancel.clone()),
        crypto: None,
    };

    let window_for_task = window.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let _priority_guard = sys_utils::PriorityGuard::new();
        let mut reporter = TauriProgress::new(&window_for_task);
        core_decompress(decompress_request, &mut reporter)
    })
    .await
    .map_err(|e| format!("调度错误: {}", e))?
    .map_err(|e| e.to_string());

    clear_active_cancel(&state);
    end_operation(&window, &state);

    result.map(|r| OperationResponse {
        summary: r.summary(),
        output_path: r.output_path.to_string_lossy().to_string(),
    })
}

#[tauri::command]
async fn cancel_operation(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(guard) = state.cancel_token.lock() {
        if let Some(token) = guard.as_ref() {
            token.cancel();
            return Ok(());
        }
    }
    Err("当前没有进行中的任务".to_string())
}

#[tauri::command]
async fn pause_operation(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(guard) = state.cancel_token.lock() {
        if let Some(token) = guard.as_ref() {
            token.pause();
            return Ok(());
        }
    }
    Err("当前没有进行中的任务".to_string())
}

#[tauri::command]
async fn resume_operation(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(guard) = state.cancel_token.lock() {
        if let Some(token) = guard.as_ref() {
            token.resume();
            return Ok(());
        }
    }
    Err("当前没有进行中的任务".to_string())
}

#[tauri::command]
async fn register_context_menu() -> Result<(), String> {
    win_registry::register_context_menu()
}

#[tauri::command]
async fn register_file_associations() -> Result<(), String> {
    win_registry::register_file_associations()
}

#[tauri::command]
async fn unregister_context_menu() -> Result<(), String> {
    win_registry::unregister_context_menu()
}

#[tauri::command]
async fn unregister_file_associations() -> Result<(), String> {
    win_registry::unregister_file_associations()
}

#[tauri::command]
async fn unregister_shell_integration() -> Result<(), String> {
    win_registry::unregister_shell_integration()
}

#[tauri::command]
fn get_initial_path(state: State<'_, Mutex<Option<String>>>) -> Option<String> {
    state.lock().ok().and_then(|guard| guard.clone())
}

#[tauri::command]
fn verify_archive(path: String) -> Result<VerificationResult, String> {
    let p = std::path::PathBuf::from(&path);
    core_verify_archive(&p).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_hardware_info() -> Result<HardwareInfoDisplay, String> {
    Ok(hw_display(&core_get_hardware_info()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    if std::env::args().any(|a| a == "--unregister-shell") {
        match win_registry::unregister_shell_integration() {
            Ok(()) => return,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }

    let initial_path = std::env::args().nth(1);

    tauri::Builder::default()
        .manage(Mutex::new(initial_path))
        .manage(AppState {
            cancel_token: Mutex::new(None),
            operation_active: AtomicBool::new(false),
        })
        .setup(|app| {
            TrayController::setup(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.operation_active.load(Ordering::Relaxed) {
                    let _ = window.hide();
                    TrayController::set_tooltip(
                        window.app_handle(),
                        "BearCompress — 任务进行中，点击托盘图标恢复窗口",
                    );
                    api.prevent_close();
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.len() > 1 && std::path::Path::new(&args[1]).exists() {
                let new_path = args[1].clone();
                let _ = app.emit("new-instance-path", new_path);
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                let _ = window.unminimize();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            analyze_path,
            compress_files,
            decompress_files,
            cancel_operation,
            pause_operation,
            resume_operation,
            hide_to_tray,
            register_context_menu,
            register_file_associations,
            unregister_context_menu,
            unregister_file_associations,
            unregister_shell_integration,
            get_initial_path,
            get_hardware_info,
            verify_archive,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
