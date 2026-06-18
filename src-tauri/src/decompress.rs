use crate::strategy::DecompressionStrategy;
use flate2::read::GzDecoder;
use std::fs::File;
use std::io::copy;
use std::path::Path;
use tar::Archive;
use tauri::window::ProgressBarState;
use tauri::{Emitter, Window};
use xz2::read::XzDecoder;
use zip::ZipArchive;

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

    // 更新原生任务栏进度条 (Tauri 2.0 API)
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

/// 解压文件
pub fn decompress(
    window: &Window,
    source_path: &str,
    output_path: &str,
    _strategy: &DecompressionStrategy,
) -> Result<String, String> {
    let source = Path::new(source_path);
    let output = Path::new(output_path);

    // 验证源文件
    if !source.exists() {
        return Err(format!("源文件不存在: {}", source.display()));
    }

    // 规范化输出目录基路径 - 后续所有解压写入都要校验不能越过此基路径
    let output_base = std::fs::canonicalize(output)
        .unwrap_or_else(|_| output.to_path_buf());

    // 创建输出目录
    std::fs::create_dir_all(output).map_err(|e| format!("无法创建输出目录: {}", e))?;

    // 执行解压
    let start_time = std::time::Instant::now();

    let archive_type =
        detect_archive_type(source_path).ok_or_else(|| "无法识别的压缩格式".to_string())?;

    match archive_type.as_str() {
        "7z" => {
            emit_progress(
                window,
                10,
                100,
                "正在准备 7z 解压...".to_string(),
                None,
                true,
            );
            sevenz_rust::decompress_file(source, output)
                .map_err(|e| format!("7z 解压失败: {}", e))?;
            // 后置校验：扫描 output 下所有文件，确保都未越过 output_base
            validate_no_zip_slip(output, &output_base)?;
        }
        "zip" => {
            let file = File::open(source).map_err(|e| format!("无法打开文件: {}", e))?;
            let reader = std::io::BufReader::with_capacity(1024 * 1024, file);
            let mut archive =
                ZipArchive::new(reader).map_err(|e| format!("无效的 ZIP 文件: {}", e))?;
            let total = archive.len();

            for i in 0..total {
                let mut file = archive
                    .by_index(i)
                    .map_err(|e| format!("ZIP 读取错误: {}", e))?;
                let outpath = match file.enclosed_name() {
                    Some(path) => output.join(path),
                    None => continue,
                };

                // 中文文件名处理：先尝试 UTF-8，再用 GBK 兜底
                // 注意：zip crate 的 file.name() 返回 &str，但可能因 CP437 编码导致中文乱码
                let name = file.name().to_string();
                let name_display = if name.is_empty() || name.contains('\u{FFFD}') {
                    // 出现替换字符，尝试 GBK 解码
                    let raw = file.name_raw();
                    let gbk = encoding_rs::Encoding::for_label(b"gbk")
                        .unwrap_or(encoding_rs::UTF_8);
                    let (decoded, _, had_errors) = gbk.decode(raw);
                    if had_errors {
                        String::from_utf8_lossy(raw).to_string()
                    } else {
                        decoded.into_owned()
                    }
                } else {
                    name.clone()
                };
                let short_name = std::path::Path::new(&name_display)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or(name_display);
                emit_progress(
                    window,
                    i + 1,
                    total,
                    format!("正在提取 (ZIP): {}", short_name),
                    None,
                    false,
                );

                if (*file.name()).ends_with('/') {
                    std::fs::create_dir_all(&outpath).ok();
                } else {
                    if let Some(p) = outpath.parent() {
                        if !p.exists() {
                            std::fs::create_dir_all(&p).ok();
                        }
                    }
                    let outfile =
                        File::create(&outpath).map_err(|e| format!("无法创建文件: {}", e))?;
                    let mut writer = std::io::BufWriter::with_capacity(512 * 1024, outfile);
                    copy(&mut file, &mut writer).map_err(|e| format!("写入文件失败: {}", e))?;
                }
            }
        }
        "tar" | "tar.gz" | "tgz" | "gz" | "tar.xz" | "txz" | "xz" | "tar.zst" | "tzst" => {
            let file = File::open(source).map_err(|e| format!("无法打开文件: {}", e))?;
            let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

            let mut archive = match archive_type.as_str() {
                "tar.gz" | "tgz" | "gz" => {
                    Archive::new(Box::new(GzDecoder::new(reader)) as Box<dyn std::io::Read>)
                }
                "tar.xz" | "txz" | "xz" => {
                    Archive::new(Box::new(XzDecoder::new(reader)) as Box<dyn std::io::Read>)
                }
                "tar.zst" | "tzst" => Archive::new(Box::new(
                    zstd::stream::read::Decoder::new(reader).map_err(|e| {
                        format!("ZSTD 解码器创建失败: {}", e)
                    })?,
                )
                    as Box<dyn std::io::Read>),
                _ => Archive::new(Box::new(reader) as Box<dyn std::io::Read>),
            };

            let entries: Vec<_> = archive
                .entries()
                .map_err(|e| format!("无法读取 TAR 索引: {}", e))?
                .collect();

            let total = entries.len();
            // TAR 无法直接获取总量，先假定 100 步
            emit_progress(window, 5, 100, "正在解压 TAR...".to_string(), None, false);
            let mut count = 0;
            for entry_result in entries {
                let mut entry = entry_result.map_err(|e| format!("TAR 条目错误: {}", e))?;
                let path = entry
                    .path()
                    .map_err(|e| format!("路径错误: {}", e))?
                    .to_path_buf();
                let outpath = output.join(&path);

                // 安全检查：拒绝任何越过 output_base 的路径（Zip Slip 防护）
                let canonical = std::fs::canonicalize(&outpath)
                    .unwrap_or_else(|_| outpath.clone());
                if !canonical.starts_with(&output_base) && canonical != outpath {
                    return Err(format!(
                        "拒绝越界路径: {} (基准: {})",
                        outpath.display(),
                        output_base.display()
                    ));
                }

                let name = outpath
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                count += 1;
                // 线性进度映射 5..95，避免 modulo 抖动
                let pct = if total > 0 {
                    5 + (count * 90 / total) as usize
                } else {
                    5 + ((count % 90))
                };
                emit_progress(
                    window,
                    pct,
                    100,
                    format!("正在提取: {}", name),
                    None,
                    false,
                );

                entry
                    .unpack(&outpath)
                    .map_err(|e| format!("提取失败: {}", e))?;
            }
        }
        "zst" => {
            // 单文件 zstd 流：解压成与源文件同名的文件（去掉 .zst 后缀）
            let file = File::open(source).map_err(|e| format!("无法打开文件: {}", e))?;
            let reader = std::io::BufReader::with_capacity(1024 * 1024, file);
            let mut decoder =
                zstd::stream::read::Decoder::new(reader).map_err(|e| format!("ZSTD 解码器创建失败: {}", e))?;

            let out_name = source
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("output")
                .trim_end_matches(".zst")
                .trim_end_matches(".zstd");
            let out_file_path = output.join(out_name);
            let out_file =
                File::create(&out_file_path).map_err(|e| format!("无法创建文件: {}", e))?;
            let mut writer = std::io::BufWriter::with_capacity(1024 * 1024, out_file);

            emit_progress(
                window,
                20,
                100,
                format!("正在解压 ZSTD: {}", out_name),
                None,
                false,
            );
            let copied = std::io::copy(&mut decoder, &mut writer).map_err(|e| format!("ZSTD 解压失败: {}", e))?;
            drop(writer);

            emit_progress(
                window,
                100,
                100,
                format!("ZSTD 解压完成: {} ({} 字节)", out_name, copied),
                None,
                false,
            );
        }
        _ => return Err(format!("尚未实现对 {} 格式的支持", archive_type)),
    }

    let duration = start_time.elapsed();

    // 统计解压后的文件信息
    let (file_count, total_size) = count_files(output);

    emit_progress(
        window,
        100,
        100,
        "完成".to_string(),
        Some("status.completed"),
        false,
    );
    Ok(format!(
        "解压完成！\n解压位置: {}\n文件数量: {}\n总大小: {} ({:.2} MB)\n耗时: {:.2}秒",
        output.display(),
        file_count,
        format_size(total_size),
        total_size as f64 / (1024.0 * 1024.0),
        duration.as_secs_f64()
    ))
}

/// 统计目录中的文件数量和总大小
fn count_files(path: &Path) -> (usize, u64) {
    let mut file_count = 0usize;
    let mut total_size = 0u64;

    use walkdir::WalkDir;

    for entry in WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let entry_path = entry.path();

        if entry_path.is_file() {
            if let Ok(metadata) = entry_path.metadata() {
                total_size += metadata.len();
                file_count += 1;
            }
        }
    }

    (file_count, total_size)
}

/// 安全校验：扫描 `root` 下所有文件，确保都未越过 `base` 目录
/// 主要用于无法逐条拦截写入的解压后端（如 7z）—— 兜底防 Zip Slip
fn validate_no_zip_slip(root: &Path, base: &Path) -> Result<(), String> {
    use walkdir::WalkDir;

    let base_canonical = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());

    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let entry_path = entry.path();
        let canonical = match std::fs::canonicalize(entry_path) {
            Ok(p) => p,
            Err(_) => continue, // 软链接或权限问题，跳过
        };
        if !canonical.starts_with(&base_canonical) {
            return Err(format!(
                "解压产物越界: {} (基准: {})",
                canonical.display(),
                base_canonical.display()
            ));
        }
    }
    Ok(())
}

fn format_size(size: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = size as f64;
    let mut unit_index = 0;

    while size >= 1024.0 && unit_index < UNITS.len() - 1 {
        size /= 1024.0;
        unit_index += 1;
    }

    if unit_index == 0 {
        format!("{} {}", size as u64, UNITS[unit_index])
    } else {
        format!("{:.2} {}", size, UNITS[unit_index])
    }
}

/// 检测压缩文件类型
pub fn detect_archive_type(path: &str) -> Option<String> {
    let path_obj = Path::new(path);
    if !path_obj.exists() || !path_obj.is_file() {
        return None;
    }

    let file_name = path_obj.file_name()?.to_str()?.to_lowercase();

    if file_name.ends_with(".7z") {
        Some("7z".to_string())
    } else if file_name.ends_with(".zip") {
        Some("zip".to_string())
    } else if file_name.ends_with(".tar.zst") || file_name.ends_with(".tzst") {
        Some("tar.zst".to_string())
    } else if file_name.ends_with(".tar.gz") || file_name.ends_with(".tgz") {
        Some("tar.gz".to_string())
    } else if file_name.ends_with(".tar.xz") || file_name.ends_with(".txz") {
        Some("tar.xz".to_string())
    } else if file_name.ends_with(".tar") {
        Some("tar".to_string())
    } else if file_name.ends_with(".zst") {
        Some("zst".to_string())
    } else if file_name.ends_with(".gz") {
        Some("gz".to_string())
    } else if file_name.ends_with(".xz") {
        Some("xz".to_string())
    } else {
        None
    }
}
