mod compress;
mod decompress;
mod file_analyzer;
mod hardware;
mod strategy;
mod sys_utils;
mod win_registry;

use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct AnalyzeRequest {
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct AnalyzeResponse {
    pub success: bool,
    pub message: String,
    pub message_key: Option<String>,
    pub message_params: Option<Vec<String>>,
    pub file_info: Option<FileAnalysisInfo>,
    pub hardware_info: Option<HardwareInfoDisplay>,
    pub strategy_report: Option<strategy::StrategyReport>,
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
}

#[derive(Debug, Clone, Serialize)]
pub struct ProgressPayload {
    pub current: usize,
    pub total: usize,
    pub message: String,
    pub message_key: Option<String>,
    pub message_params: Option<Vec<String>>,
    pub percentage: f32,
    pub is_indeterminate: bool,
}

/// 分析文件路径
#[tauri::command]
async fn analyze_path(path: String) -> Result<AnalyzeResponse, String> {
    // 获取硬件信息
    let hw_info = hardware::get_hardware_info();
    let hardware_info_display = HardwareInfoDisplay {
        cpu_cores: hw_info.cpu_cores,
        p_cores: hw_info.p_cores,
        e_cores: hw_info.e_cores,
        cpu_usage: hw_info.cpu_usage,
        total_memory_gb: hw_info.total_memory as f64 / (1024.0 * 1024.0 * 1024.0),
        available_memory_gb: hw_info.available_memory as f64 / (1024.0 * 1024.0 * 1024.0),
    };

    // 分析文件
    let file_analysis = match file_analyzer::analyze_path(&path) {
        Ok(analysis) => analysis,
        Err(e) => {
            return Ok(AnalyzeResponse {
                success: false,
                message: e,
                message_key: None,
                message_params: None,
                file_info: None,
                hardware_info: Some(hardware_info_display),
                strategy_report: None,
            });
        }
    };

    // 检测是否为压缩包
    let archive_type = decompress::detect_archive_type(&path);
    let is_archive = archive_type.is_some();

    let file_info = FileAnalysisInfo {
        total_size: file_analysis.total_size,
        file_count: file_analysis.file_count,
        dir_count: file_analysis.dir_count,
        is_single_file: file_analysis.is_single_file,
        path: file_analysis.path.clone(),
        formatted_size: file_analyzer::format_size(file_analysis.total_size),
        is_archive,
        archive_type: archive_type.clone(),
    };

    // 生成策略报告
    let strategy_report = strategy::generate_strategy_report(&file_analysis, &hw_info, !is_archive);

    Ok(AnalyzeResponse {
        success: true,
        message: format!(
            "分析完成: {}",
            file_analyzer::format_size(file_analysis.total_size)
        ),
        message_key: Some("status.analysis_success".to_string()),
        message_params: Some(vec![file_analyzer::format_size(file_analysis.total_size)]),
        file_info: Some(file_info),
        hardware_info: Some(hardware_info_display),
        strategy_report: Some(strategy_report),
    })
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CompressRequest {
    pub source_path: String,
    pub output_path: Option<String>,
    pub format: Option<String>,
}

/// 压缩文件或文件夹
#[tauri::command]
async fn compress_files(window: tauri::Window, request: CompressRequest) -> Result<String, String> {
    // 性能优化：并行执行硬件检测和文件分析
    let path_for_analysis = request.source_path.clone();
    let handle_file =
        tauri::async_runtime::spawn(async move { file_analyzer::analyze_path(&path_for_analysis) });
    let handle_hw = tauri::async_runtime::spawn(async move { hardware::get_hardware_info() });

    let file_analysis = handle_file
        .await
        .map_err(|e| format!("后台任务失败 (文件分析): {}", e))??;
    let hw_info = handle_hw
        .await
        .map_err(|e| format!("后台任务失败 (硬件检测): {}", e))?;

    // 决定压缩策略
    let strategy = strategy::determine_compression_strategy(&file_analysis, &hw_info);

    // 确定输出路径
    let output_path = file_analyzer::get_output_path(
        &request.source_path,
        request.output_path.clone(),
        true,
        request.format.as_deref(),
    )?;

    // 执行压缩 (使用 spawn_blocking 防止阻塞异步运行时)
    // 在阻塞线程内启用 BELOW_NORMAL_PRIORITY，任务结束后自动恢复 (PriorityGuard RAII)
    let source_path = request.source_path.clone();
    let output_path_clone = output_path.clone();
    let strategy_clone = strategy.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _priority_guard = sys_utils::PriorityGuard::new();
        compress::compress(&window, &source_path, &output_path_clone, &strategy_clone)
    })
    .await
    .map_err(|e| format!("调度错误: {}", e))?
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DecompressRequest {
    pub source_path: String,
    pub output_path: Option<String>,
}

/// 解压7z文件
#[tauri::command]
async fn decompress_files(
    window: tauri::Window,
    request: DecompressRequest,
) -> Result<String, String> {
    // 验证文件类型
    if decompress::detect_archive_type(&request.source_path).is_none() {
        return Err("不支持的压缩文件格式".to_string());
    }

    // 性能优化：并行执行硬件检测和文件分析
    let path_for_analysis = request.source_path.clone();
    let handle_file =
        tauri::async_runtime::spawn(async move { file_analyzer::analyze_path(&path_for_analysis) });
    let handle_hw = tauri::async_runtime::spawn(async move { hardware::get_hardware_info() });

    let file_analysis = handle_file
        .await
        .map_err(|e| format!("后台任务失败 (文件分析): {}", e))??;
    let hw_info = handle_hw
        .await
        .map_err(|e| format!("后台任务失败 (硬件检测): {}", e))?;

    // 决定解压策略
    let strategy = strategy::determine_decompression_strategy(&file_analysis, &hw_info);

    // 确定输出路径
    let output_path = file_analyzer::get_output_path(
        &request.source_path,
        request.output_path.clone(),
        false,
        None,
    )?;

    // 执行解压 (使用 spawn_blocking 防止阻塞异步运行时)
    // 在阻塞线程内启用 BELOW_NORMAL_PRIORITY，任务结束后自动恢复 (PriorityGuard RAII)
    let source_path = request.source_path.clone();
    let output_path_clone = output_path.clone();
    let strategy_clone = strategy.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let _priority_guard = sys_utils::PriorityGuard::new();
        decompress::decompress(&window, &source_path, &output_path_clone, &strategy_clone)
    })
    .await
    .map_err(|e| format!("调度错误: {}", e))?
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
fn get_initial_path(state: State<'_, Mutex<Option<String>>>) -> Option<String> {
    // 不要 .unwrap() Mutex - 如果 poisoning (其他线程 panic 时持锁) 会导致整个进程崩溃
    state.lock().ok().and_then(|guard| guard.clone())
}

#[tauri::command]
async fn get_hardware_info() -> Result<HardwareInfoDisplay, String> {
    let hw_info = hardware::get_hardware_info();
    Ok(HardwareInfoDisplay {
        cpu_cores: hw_info.cpu_cores,
        p_cores: hw_info.p_cores,
        e_cores: hw_info.e_cores,
        cpu_usage: hw_info.cpu_usage,
        total_memory_gb: hw_info.total_memory as f64 / (1024.0 * 1024.0 * 1024.0),
        available_memory_gb: hw_info.available_memory as f64 / (1024.0 * 1024.0 * 1024.0),
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_path = std::env::args().nth(1);

    tauri::Builder::default()
        .manage(Mutex::new(initial_path))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // 当新实例启动时，获取第一个参数（文件路径）并通知前端
            if args.len() > 1 {
                let new_path = args[1].clone();
                let _ = app.emit("new-instance-path", new_path);
            }
            // 聚焦现有窗口
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_focus();
                let _ = window.unminimize();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            analyze_path,
            compress_files,
            decompress_files,
            register_context_menu,
            register_file_associations,
            get_initial_path,
            get_hardware_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
