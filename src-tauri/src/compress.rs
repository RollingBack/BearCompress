use crate::file_analyzer::{analyze_path, format_size};
use crate::strategy::CompressionStrategy;
use flate2::write::GzEncoder;
use flate2::Compression;
use sevenz_rust::SevenZWriter;
use std::fs::File;

use std::path::Path;
use tauri::{window::ProgressBarState, Emitter, Window};
use walkdir::WalkDir;
use xz2::write::XzEncoder;

fn emit_progress(
    window: &Window,
    current: usize,
    total: usize,
    message: String,
    key: Option<&str>,
    is_indeterminate: bool,
) {
    let percentage = if total > 0 {
        (current as f32 / total as f32) * 100.0
    } else {
        0.0
    };

    // 更新原生任务栏进度条 (Tauri 2.0 API: 0-100 整数)
    if total > 0 {
        let _ = window.set_progress_bar(ProgressBarState {
            progress: Some(percentage as u64),
            status: if is_indeterminate {
                Some(tauri::window::ProgressBarStatus::Indeterminate)
            } else {
                None
            },
        });
    }

    let _ = window.emit(
        "progress",
        crate::ProgressPayload {
            current,
            total,
            message,
            message_key: key.map(|k| k.to_string()),
            message_params: None,
            percentage,
            is_indeterminate,
        },
    );
}

/// 压缩单个文件或文件夹
pub fn compress(
    window: &Window,
    source_path: &str,
    output_path: &str,
    strategy: &CompressionStrategy,
) -> Result<String, String> {
    let source = Path::new(source_path);
    let output = Path::new(output_path);

    if !source.exists() {
        return Err(format!("源路径不存在: {}", source.display()));
    }

    let file_analysis = analyze_path(source_path)?;

    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("无法创建输出目录: {}", e))?;
    }

    let start_time = std::time::Instant::now();

    let ext = output
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_else(|| "7z".to_string());

    match ext.as_str() {
        "7z" => {
            if file_analysis.is_single_file {
                compress_7z_single(window, source, output)?;
            } else {
                compress_7z_dir(window, source, output)?;
            }
        }
        "zip" => {
            compress_zip(window, source, output, strategy)?;
        }
        "tar" => {
            compress_tar(window, source, output, None, strategy)?;
        }
        "gz" | "tgz" => {
            compress_tar(window, source, output, Some("gz"), strategy)?;
        }
        "xz" | "txz" => {
            compress_tar(window, source, output, Some("xz"), strategy)?;
        }
        _ => return Err(format!("尚未实现对 .{} 格式的压缩支持", ext)),
    }

    let duration = start_time.elapsed();
    let output_size = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);

    let compression_ratio = if file_analysis.total_size > 0 {
        (output_size as f64 / file_analysis.total_size as f64) * 100.0
    } else {
        100.0
    };

    Ok(format!(
        "压缩完成！\n格式: {}\n原始大小: {}\n压缩后大小: {}\n压缩率: {:.1}%\n耗时: {:.2}秒",
        ext.to_uppercase(),
        format_size(file_analysis.total_size),
        format_size(output_size),
        compression_ratio,
        duration.as_secs_f64()
    ))
}

fn compress_7z_single(window: &Window, source: &Path, output: &Path) -> Result<(), String> {
    println!(
        "Starting 7z single file compression: {} -> {}",
        source.display(),
        output.display()
    );
    emit_progress(
        window,
        0,
        1,
        format!("正在准备 7z 压缩: {}", source.display()),
        None,
        true,
    );
    let mut writer = SevenZWriter::create(output).map_err(|e| {
        let err = format!("创建 7z 失败: {}", e);
        println!("Error: {}", err);
        err
    })?;
    writer.push_source_path(source, |_| true).map_err(|e| {
        let err = format!("添加文件失败: {}", e);
        println!("Error: {}", err);
        err
    })?;
    writer.finish().map_err(|e| {
        let err = format!("压缩失败: {}", e);
        println!("Error: {}", err);
        err
    })?;
    println!("7z compression finished successfully.");
    emit_progress(window, 1, 1, "7z 压缩完成".to_string(), None, false);
    Ok(())
}

fn compress_7z_dir(window: &Window, source: &Path, output: &Path) -> Result<(), String> {
    let entries: Vec<_> = WalkDir::new(source)
        .into_iter()
        .filter_map(|e| e.ok())
        .collect();
    let total = entries.iter().filter(|e| e.path().is_file()).count();
    let mut current = 0;

    let mut writer = SevenZWriter::create(output).map_err(|e| format!("创建 7z 失败: {}", e))?;
    for entry in entries {
        if entry.path().is_file() {
            current += 1;
            let path_display = entry
                .path()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            emit_progress(
                window,
                current,
                total,
                format!("正在添加 (7z): {}", path_display),
                None,
                false,
            );

            writer
                .push_source_path(entry.path(), |_| true)
                .map_err(|e| format!("添加文件 {} 失败: {}", entry.path().display(), e))?;
        }
    }
    writer.finish().map_err(|e| e.to_string())?;
    emit_progress(
        window,
        100,
        100,
        "完成".to_string(),
        Some("status.completed"),
        false,
    );
    Ok(())
}

fn compress_zip(
    window: &Window,
    source: &Path,
    output: &Path,
    strategy: &CompressionStrategy,
) -> Result<(), String> {
    let entries: Vec<_> = WalkDir::new(source)
        .into_iter()
        .filter_map(|e| e.ok())
        .collect();
    let total = entries.len();
    let mut current = 0;

    let file = File::create(output).map_err(|e| format!("创建文件失败: {}", e))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file); // 1MB buffer
    let mut zip = zip::ZipWriter::new(writer);

    let method = if strategy.compression_level > 0 {
        zip::CompressionMethod::Deflated
    } else {
        zip::CompressionMethod::Stored
    };

    let options = zip::write::SimpleFileOptions::default()
        .compression_method(method)
        .unix_permissions(0o755);

    let prefix = source.parent().unwrap_or(Path::new(""));

    for entry in entries {
        current += 1;
        let path = entry.path();
        let name = path.strip_prefix(prefix).unwrap();
        let name_str = name.to_str().unwrap().replace("\\", "/");
        emit_progress(
            window,
            current,
            total,
            format!("正在添加 (ZIP): {}", name_str),
            None,
            false,
        );

        if path.is_file() {
            zip.start_file(name_str, options)
                .map_err(|e| format!("ZIP 错误: {}", e))?;
            let mut f = File::open(path).map_err(|e| format!("无法打开文件: {}", e))?;
            std::io::copy(&mut f, &mut zip).map_err(|e| format!("拷贝数据失败: {}", e))?;
        } else if !name.as_os_str().is_empty() {
            zip.add_directory(name_str, options)
                .map_err(|e| format!("ZIP 错误: {}", e))?;
        }
    }
    zip.finish().map_err(|e| format!("ZIP 完成失败: {}", e))?;
    Ok(())
}

fn compress_tar(
    window: &Window,
    source: &Path,
    output: &Path,
    filter: Option<&str>,
    strategy: &CompressionStrategy,
) -> Result<(), String> {
    emit_progress(
        window,
        0,
        100,
        "正在启动 TAR 压缩...".to_string(),
        None,
        false,
    );
    let file = File::create(output).map_err(|e| format!("创建文件失败: {}", e))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);

    // 顶层目录前缀：保留 source 的 basename 作为归档根，便于解压后保留原始目录结构
    let top = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("无法获取源路径名: {}", source.display()))?;

    match filter {
        Some("gz") => {
            emit_progress(
                window,
                10,
                100,
                "正在进行 GZIP 编码...".to_string(),
                None,
                false,
            );
            let level = match strategy.compression_level {
                0 => Compression::none(),
                1..=3 => Compression::fast(),
                7..=9 => Compression::best(),
                _ => Compression::default(),
            };
            let enc = GzEncoder::new(writer, level);
            let mut tar = tar::Builder::new(enc);
            tar.append_dir_all(top, source)
                .map_err(|e| format!("TAR.GZ 错误: {}", e))?;
            emit_progress(window, 90, 100, "正在完成写入...".to_string(), None, false);
            tar.finish()
                .map_err(|e| format!("TAR.GZ 完成失败: {}", e))?;
        }
        Some("xz") => {
            emit_progress(
                window,
                10,
                100,
                "正在进行 XZ 编码...".to_string(),
                None,
                false,
            );
            let level = strategy.compression_level.clamp(0, 9) as u32;
            let enc = XzEncoder::new(writer, level);
            let mut tar = tar::Builder::new(enc);
            tar.append_dir_all(top, source)
                .map_err(|e| format!("TAR.XZ 错误: {}", e))?;
            emit_progress(window, 90, 100, "正在完成写入...".to_string(), None, false);
            tar.finish()
                .map_err(|e| format!("TAR.XZ 完成失败: {}", e))?;
        }
        _ => {
            let mut tar = tar::Builder::new(writer);
            tar.append_dir_all(top, source)
                .map_err(|e| format!("TAR 错误: {}", e))?;
            tar.finish().map_err(|e| format!("TAR 完成失败: {}", e))?;
        }
    }
    emit_progress(window, 100, 100, "压缩完成".to_string(), None, false);
    Ok(())
}
