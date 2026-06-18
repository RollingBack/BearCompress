use std::fs;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, serde::Serialize)]
pub struct FileAnalysis {
    pub total_size: u64,      // 总大小（字节）
    pub file_count: usize,    // 文件数量
    pub dir_count: usize,     // 目录数量
    pub is_single_file: bool, // 是否是单个文件
    pub path: String,         // 路径
}

pub fn analyze_path(path: &str) -> Result<FileAnalysis, String> {
    let path = Path::new(path);

    if !path.exists() {
        return Err(format!("路径不存在: {}", path.display()));
    }

    let metadata = fs::metadata(path).map_err(|e| format!("无法读取文件信息: {}", e))?;

    if metadata.is_file() {
        // 单个文件
        Ok(FileAnalysis {
            total_size: metadata.len(),
            file_count: 1,
            dir_count: 0,
            is_single_file: true,
            path: path.to_string_lossy().to_string(),
        })
    } else if metadata.is_dir() {
        // 目录，需要递归扫描
        let mut total_size = 0u64;
        let mut file_count = 0usize;
        let mut dir_count = 0usize;

        for entry in WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                dir_count += 1;
            } else {
                if let Ok(meta) = entry_path.metadata() {
                    total_size += meta.len();
                    file_count += 1;
                }
            }
        }

        Ok(FileAnalysis {
            total_size,
            file_count,
            dir_count,
            is_single_file: false,
            path: path.to_string_lossy().to_string(),
        })
    } else {
        Err(format!("不支持的文件类型: {}", path.display()))
    }
}

pub fn format_size(size: u64) -> String {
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

pub fn get_output_path(
    input_path: &str,
    output_path: Option<String>,
    is_compress: bool,
    format: Option<&str>,
) -> Result<String, String> {
    let input = Path::new(input_path);

    if let Some(output) = output_path {
        // 即使用户显式提供了输出路径，也确保父目录存在
        if let Some(parent) = Path::new(&output).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        return Ok(output);
    }

    let input_name = input
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "无法获取文件名".to_string())?;

    let input_parent = input.parent().and_then(|p| p.to_str()).unwrap_or(".");

    if is_compress {
        // 使用指定的格式，默认为 7z
        // zstd 的目录约定是先把目录打成 tar，再用 zstd 流压缩 → .tar.zst
        let ext = format.unwrap_or("7z");
        let suffix = match ext {
            "zst" | "zstd" => "tar.zst",
            _ => ext,
        };
        Ok(format!("{}\\{}.{}", input_parent, input_name, suffix))
    } else {
        // 解压时，移除已知的后缀得到基础名
        let suffixes = [
            ".tar.zst", ".tar.gz", ".tar.xz", ".tar", ".tzst", ".tgz", ".txz",
            ".zst", ".7z", ".zip", ".gz", ".xz",
        ];
        let mut base_name = input_name.to_string();
        for suffix in suffixes {
            if input_name.to_lowercase().ends_with(suffix) {
                base_name = input_name[..input_name.len() - suffix.len()].to_string();
                break;
            }
        }
        // 始终作为子目录（带末尾分隔符），而不是同级文件
        // 如果目标目录已存在，自动加 _N 后缀避免覆盖
        let candidate = std::path::PathBuf::from(input_parent).join(&base_name);
        let unique = next_unique_dir(&candidate);
        Ok(unique.to_string_lossy().to_string())
    }
}

/// 给定一个候选目录路径，如果已存在则返回 `name_2`、`name_3`... 等不冲突的路径
fn next_unique_dir(candidate: &Path) -> std::path::PathBuf {
    if !candidate.exists() {
        return candidate.to_path_buf();
    }
    let parent = candidate.parent().unwrap_or_else(|| Path::new("."));
    let stem = candidate
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    for n in 2..=999 {
        let next = parent.join(format!("{}_{}", stem, n));
        if !next.exists() {
            return next;
        }
    }
    // 兜底：所有 _N 都冲突，加时间戳
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    parent.join(format!("{}_{}", stem, ts))
}
