use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveFormat {
    Zstd,
    Zip,
    SevenZ,
    Tar,
    TarGz,
    TarXz,
    Bzip2,
}

impl ArchiveFormat {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "zst" | "zstd" | "tar.zst" => Some(ArchiveFormat::Zstd),
            "zip" => Some(ArchiveFormat::Zip),
            "7z" => Some(ArchiveFormat::SevenZ),
            "tar" => Some(ArchiveFormat::Tar),
            "tar.gz" | "tgz" | "gz" => Some(ArchiveFormat::TarGz),
            "tar.xz" | "txz" | "xz" => Some(ArchiveFormat::TarXz),
            "bz2" | "bzip2" => Some(ArchiveFormat::Bzip2),
            _ => None,
        }
    }

    pub fn default_format() -> Self {
        ArchiveFormat::Zstd
    }

    /// 根据单文件/目录决定输出后缀
    pub fn output_suffix(self, is_single_file: bool) -> &'static str {
        match self {
            ArchiveFormat::Zstd => {
                if is_single_file {
                    "zst"
                } else {
                    "tar.zst"
                }
            }
            ArchiveFormat::Zip => "zip",
            ArchiveFormat::SevenZ => "7z",
            ArchiveFormat::Tar => "tar",
            ArchiveFormat::TarGz => "tar.gz",
            ArchiveFormat::TarXz => "tar.xz",
            ArchiveFormat::Bzip2 => "bz2",
        }
    }

    /// 从输出文件路径推断格式
    pub fn from_output_path(path: &Path) -> Option<Self> {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();

        if name.ends_with(".tar.zst") || name.ends_with(".tzst") {
            Some(ArchiveFormat::Zstd)
        } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
            Some(ArchiveFormat::TarGz)
        } else if name.ends_with(".tar.xz") || name.ends_with(".txz") {
            Some(ArchiveFormat::TarXz)
        } else if name.ends_with(".bz2") {
            Some(ArchiveFormat::Bzip2)
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            Self::from_str(ext)
        } else {
            None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ArchiveFormat::Zstd => "ZSTD",
            ArchiveFormat::Zip => "ZIP",
            ArchiveFormat::SevenZ => "7Z",
            ArchiveFormat::Tar => "TAR",
            ArchiveFormat::TarGz => "TAR.GZ",
            ArchiveFormat::TarXz => "TAR.XZ",
            ArchiveFormat::Bzip2 => "BZIP2",
        }
    }
}

/// 检测压缩包类型（用于解压）
pub fn detect_archive_type(path: &Path) -> Option<String> {
    if !path.exists() || !path.is_file() {
        return None;
    }

    let file_name = path.file_name()?.to_str()?.to_lowercase();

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
    } else if file_name.ends_with(".zst") || file_name.ends_with(".zstd") {
        Some("zst".to_string())
    } else if file_name.ends_with(".gz") {
        Some("gz".to_string())
    } else if file_name.ends_with(".xz") {
        Some("xz".to_string())
    } else if file_name.ends_with(".bz2") {
        Some("bz2".to_string())
    } else {
        None
    }
}
