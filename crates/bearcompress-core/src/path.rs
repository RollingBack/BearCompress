use crate::error::{err, Result};
use crate::i18n_message::{i18n, i18n1};
use crate::format::ArchiveFormat;
use std::path::{Component, Path, PathBuf};

/// 解析压缩/解压输出路径
pub fn resolve_output_path(
    input: &Path,
    explicit_output: Option<PathBuf>,
    is_compress: bool,
    format: Option<ArchiveFormat>,
) -> Result<PathBuf> {
    if let Some(output) = explicit_output {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        return Ok(output);
    }

    let input_name = input
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| err(i18n("error.filename_unavailable")))?;

    let input_parent = input.parent().unwrap_or_else(|| Path::new("."));

    if is_compress {
        let fmt = format.unwrap_or(ArchiveFormat::default_format());
        let is_file = input.is_file();
        let suffix = fmt.output_suffix(is_file);
        Ok(input_parent.join(format!("{}.{}", input_name, suffix)))
    } else {
        let base_name = strip_archive_suffix(input_name);
        let candidate = input_parent.join(&base_name);
        Ok(next_unique_path(&candidate))
    }
}

/// 长后缀优先，避免 `.zstd` 被误匹配为 `.zst`
pub fn strip_archive_suffix(name: &str) -> String {
    let lower = name.to_lowercase();
    const SUFFIXES: &[&str] = &[
        ".tar.zst", ".tar.gz", ".tar.xz", ".tar", ".tzst", ".tgz", ".txz", ".zstd", ".zst",
        ".7z", ".zip", ".gz", ".xz",
    ];
    for suffix in SUFFIXES {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name.to_string()
}

/// 若路径已存在则自动编号（文件或目录均适用）
/// 使用原子创建避免竞态条件：先尝试创建，失败则递增编号。
pub fn next_unique_path(candidate: &Path) -> PathBuf {
    if !candidate.exists() {
        return candidate.to_path_buf();
    }
    let parent = candidate.parent().unwrap_or_else(|| Path::new("."));
    let stem = candidate
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");

    // 尝试原子创建（目录）或独占打开（文件），避免 TOCTOU
    #[cfg(any(unix, windows))]
    fn try_create_atomic(path: &Path) -> bool {
        use std::io::Write;
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(mut f) => {
                let _ = f.write_all(b"");
                true
            }
            Err(_) => false,
        }
    }
    #[cfg(not(any(unix, windows)))]
    fn try_create_atomic(_path: &Path) -> bool {
        false
    }

    if try_create_atomic(candidate) {
        let _ = std::fs::remove_file(candidate);
        return candidate.to_path_buf();
    }

    for n in 2..=999 {
        let next = parent.join(format!("{}_{}", stem, n));
        if !next.exists() {
            return next;
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    parent.join(format!("{}_{}", stem, ts))
}

/// 将相对路径安全地拼接到 base 下，拒绝 `..` 与绝对路径。
pub fn resolve_safe_child_path(base: &Path, relative: &Path) -> Result<PathBuf> {
    if relative.is_absolute() {
        return Err(err(i18n1(
            "error.absolute_path",
            relative.display().to_string(),
        )));
    }

    let mut resolved = base.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => resolved.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(err(i18n1(
                    "error.path_traversal",
                    relative.display().to_string(),
                )));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(err(i18n1(
                    "error.absolute_component",
                    relative.display().to_string(),
                )));
            }
        }
    }
    Ok(normalize_path(&resolved))
}

/// 规范化路径组件（解析 `.` / `..`，不访问文件系统）
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(p) => {
                parts.clear();
                parts.push(p.as_os_str().to_os_string());
            }
            Component::RootDir => {
                // If the last part is a Windows prefix (e.g., "C:"), append separator
                // to preserve the drive letter; otherwise treat as Unix root
                if let Some(last) = parts.last_mut() {
                    let last_str = last.to_string_lossy();
                    if last_str.contains(':') {
                        last.push("\\");
                    } else {
                        parts.clear();
                        parts.push(std::ffi::OsString::from("\\"));
                    }
                } else {
                    parts.push(std::ffi::OsString::from("\\"));
                }
            }
            Component::Normal(c) => parts.push(c.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
        }
    }
    parts.iter().fold(PathBuf::new(), |mut acc, p| {
        acc.push(p);
        acc
    })
}

/// 系统临时目录是否不可靠（例如 TEMP 被设为 `D:\` 盘符根目录）。
fn is_unreliable_temp_base(path: &Path) -> bool {
    if path.parent().is_none() {
        return true;
    }
    matches!(
        path.components().next(),
        Some(Component::Prefix(_)) if path.components().count() == 1
    )
}

fn try_create_writable_dir(path: &Path) -> Result<()> {
    std::fs::create_dir_all(path).map_err(|e| err(i18n1("error.io", e.to_string())))?;
    if !path.is_dir() {
        return Err(err(i18n1(
            "error.temp_dir_unavailable",
            path.display().to_string(),
        )));
    }
    let probe = path.join(".write_probe");
    std::fs::write(&probe, b"").map_err(|e| err(i18n1("error.io", e.to_string())))?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

fn push_unique_candidate(candidates: &mut Vec<PathBuf>, path: PathBuf) {
    if !candidates.iter().any(|c| c == &path) {
        candidates.push(path);
    }
}

/// Candidate base directories for 7z temp extraction (no directories created).
pub fn sevenz_extract_volume_candidates(prefer_near: &Path) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(parent) = prefer_near.parent() {
        if !parent.as_os_str().is_empty() {
            push_unique_candidate(&mut candidates, parent.to_path_buf());
        }
    }

    let sys_temp = std::env::temp_dir();
    if !is_unreliable_temp_base(&sys_temp) {
        push_unique_candidate(&mut candidates, sys_temp);
    }

    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        push_unique_candidate(&mut candidates, PathBuf::from(local).join("Temp"));
    }

    if candidates.is_empty() {
        candidates.push(Path::new(".").to_path_buf());
    }

    candidates
}

/// 7z 解压用的临时目录：优先与输出同盘，避免跨盘 `rename` 失败。
pub fn sevenz_extract_temp_dir(prefer_near: &Path) -> Result<PathBuf> {
    let id = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir_name = format!("bc7z_{id}");

    for base in sevenz_extract_volume_candidates(prefer_near) {
        let temp_dir = base.join(&dir_name);
        // 使用 create_dir（非 create_dir_all）实现原子创建，避免 TOCTOU 竞态
        if std::fs::create_dir(&temp_dir).is_ok() {
            // 验证可写
            let probe = temp_dir.join(".write_probe");
            if std::fs::write(&probe, b"").is_ok() {
                let _ = std::fs::remove_file(probe);
                return Ok(temp_dir);
            }
            let _ = std::fs::remove_dir(&temp_dir);
        }
    }

    Err(err(i18n("error.seven_z_temp_create")))
}

/// 判断 child 是否在 base 目录树内（优先 canonicalize，否则组件前缀比较）。
/// `normalize_path` fallback 仅在路径尚不存在、无法 canonicalize 时启用，属于 UX 兜底而非安全边界；
/// 写入路径应始终经 `resolve_safe_child_path` 校验。
pub fn is_path_within_base(child: &Path, base: &Path) -> bool {
    if let (Ok(child_canon), Ok(base_canon)) =
        (std::fs::canonicalize(child), std::fs::canonicalize(base))
    {
        return child_canon.starts_with(&base_canon);
    }

    let child_norm = normalize_path(child);
    let base_norm = normalize_path(base);
    child_norm.starts_with(&base_norm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_zstd_not_zst() {
        assert_eq!(strip_archive_suffix("archive.zstd"), "archive");
        assert_eq!(strip_archive_suffix("archive.zst"), "archive");
    }

    #[test]
    fn unreliable_temp_detects_drive_root() {
        assert!(super::is_unreliable_temp_base(Path::new(r"D:\")));
        assert!(super::is_unreliable_temp_base(Path::new(r"C:\")));
        assert!(!super::is_unreliable_temp_base(Path::new(
            r"C:\Users\foo\AppData\Local\Temp"
        )));
    }

    #[test]
    fn sevenz_temp_dir_is_writable() {
        let dir = super::sevenz_extract_temp_dir(Path::new(r"C:\Users\test\out")).unwrap();
        assert!(dir.is_dir());
        assert!(dir.file_name().unwrap().to_str().unwrap().starts_with("bc7z_"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn is_path_within_base_fallback_when_not_on_disk() {
        let base = Path::new(r"C:\nonexistent\bearcompress_base");
        let child = base.join("subdir/file.txt");
        assert!(super::is_path_within_base(&child, base));
        assert!(!super::is_path_within_base(
            &Path::new(r"C:\nonexistent\other\file.txt"),
            base
        ));
    }
}
