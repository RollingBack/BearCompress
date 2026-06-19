use crate::error::{err, Result};
use crate::i18n_message::i18n1;
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, serde::Serialize)]
pub struct FileAnalysis {
    pub total_size: u64,
    pub file_count: usize,
    pub dir_count: usize,
    pub is_single_file: bool,
    pub path: String,
}

pub fn analyze_path(path: &Path) -> Result<FileAnalysis> {
    if !path.exists() {
        return Err(err(i18n1(
            "error.path_not_found",
            path.display().to_string(),
        )));
    }

    let metadata = fs::metadata(path).map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?;

    if metadata.is_file() {
        Ok(FileAnalysis {
            total_size: metadata.len(),
            file_count: 1,
            dir_count: 0,
            is_single_file: true,
            path: path.to_string_lossy().to_string(),
        })
    } else if metadata.is_dir() {
        let entries: Vec<PathBuf> = WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok().map(|entry| entry.path().to_path_buf()))
            .collect();

        let stats = entries
            .par_iter()
            .fold(
                || (0u64, 0usize, 0usize),
                |(size, files, dirs), p| {
                    if p.is_dir() {
                        (size, files, dirs + 1)
                    } else if let Ok(meta) = p.metadata() {
                        (size + meta.len(), files + 1, dirs)
                    } else {
                        (size, files, dirs)
                    }
                },
            )
            .reduce(
                || (0u64, 0usize, 0usize),
                |(s1, f1, d1), (s2, f2, d2)| (s1 + s2, f1 + f2, d1 + d2),
            );

        Ok(FileAnalysis {
            total_size: stats.0,
            file_count: stats.1,
            dir_count: stats.2,
            is_single_file: false,
            path: path.to_string_lossy().to_string(),
        })
    } else {
        Err(err(i18n1(
            "error.unsupported_type",
            path.display().to_string(),
        )))
    }
}

/// 顺序收集目录下所有条目路径（保持 WalkDir 顺序）
pub fn collect_entries(root: &Path) -> Vec<PathBuf> {
    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok().map(|entry| entry.path().to_path_buf()))
        .collect()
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
