//! 增量备份语义：快照 ID、校验和、保留策略

use crate::compress::{compress, CompressRequest, CompressResult};
use crate::error::{err, Result};
use crate::i18n_message::{i18n, i18n1};
use crate::format::ArchiveFormat;
use crate::progress::ProgressReporter;
use crate::strategy::TierPreference;
use crate::{analyze_path, collect_entries, determine_compression_strategy, get_hardware_info};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MANIFEST_FILE: &str = "manifest.json";

/// 快照唯一标识
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotId(pub String);

impl Default for SnapshotId {
    fn default() -> Self {
        Self::new()
    }
}

impl SnapshotId {
    pub fn new() -> Self {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        Self(format!("snap_{ts}"))
    }
}

/// 单条快照元数据
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: SnapshotId,
    pub created_at: u64,
    pub source_path: String,
    pub archive_path: String,
    pub sha256: String,
    pub file_count: usize,
    pub original_size: u64,
    pub compressed_size: u64,
}

/// 备份仓库清单
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackupManifest {
    pub version: u32,
    pub snapshots: Vec<SnapshotMeta>,
}

impl BackupManifest {
    pub fn load(repo: &Path) -> Result<Self> {
        let path = repo.join(MANIFEST_FILE);
        if !path.exists() {
            return Ok(Self {
                version: 1,
                snapshots: Vec::new(),
            });
        }
        let data = fs::read_to_string(&path).map_err(|e| err(i18n1("error.manifest_read", e.to_string())))?;
        serde_json::from_str(&data).map_err(|e| err(i18n1("error.manifest_parse", e.to_string())))
    }

    pub fn save(&self, repo: &Path) -> Result<()> {
        fs::create_dir_all(repo).map_err(|e| err(i18n1("error.repo_dir_create", e.to_string())))?;
        let path = repo.join(MANIFEST_FILE);
        let data = serde_json::to_string_pretty(self)
            .map_err(|e| err(i18n1("error.manifest_serialize", e.to_string())))?;
        fs::write(&path, data).map_err(|e| err(i18n1("error.manifest_write", e.to_string())))
    }
}

/// 保留策略
#[derive(Debug, Clone, Copy)]
pub enum RetentionPolicy {
    KeepAll,
    KeepLatest(usize),
    KeepDays(u64),
}

/// 计算文件 SHA-256 十六进制摘要
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let mut hasher = Sha256::new();
    // Heap: a 1 MiB stack array overflows the default (~1 MiB) worker-thread stack.
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| err(i18n1("error.file_read", e.to_string())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// 创建快照并写入仓库
pub fn create_snapshot(
    repo: &Path,
    source: &Path,
    tier: TierPreference,
    progress: &mut dyn ProgressReporter,
) -> Result<SnapshotMeta> {
    if !source.exists() {
        return Err(err(i18n1(
            "error.source_not_found",
            source.display().to_string(),
        )));
    }

    fs::create_dir_all(repo).map_err(|e| err(i18n1("error.repo_create", e.to_string())))?;

    let analysis = analyze_path(source)?;
    let hw = get_hardware_info();
    let strategy = determine_compression_strategy(&analysis, &hw, tier);

    let id = SnapshotId::new();
    let archive_path: PathBuf = repo.join(format!("{}.tar.zst", id.0));

    let entry_paths = if analysis.is_single_file {
        None
    } else {
        Some(collect_entries(source))
    };

    let file_count = analysis.file_count;

    let result = compress(
        CompressRequest {
            source: source.to_path_buf(),
            output: archive_path.clone(),
            format: ArchiveFormat::Zstd,
            strategy,
            analysis: Some(analysis.clone()),
            entry_paths,
            cancel: None,
            compute_output_sha256: true,
            exclude_junk: false,
            crypto: None,
        },
        progress,
    )?;

    let meta = snapshot_meta_from_result(&id, source, file_count, &result)?;
    let mut manifest = BackupManifest::load(repo)?;
    manifest.snapshots.push(meta.clone());
    manifest.save(repo)?;
    Ok(meta)
}

fn snapshot_meta_from_result(
    id: &SnapshotId,
    source: &Path,
    file_count: usize,
    result: &CompressResult,
) -> Result<SnapshotMeta> {
    let created_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Ok(SnapshotMeta {
        id: id.clone(),
        created_at,
        source_path: source.to_string_lossy().to_string(),
        archive_path: result.output_path.to_string_lossy().to_string(),
        sha256: result
            .sha256
            .clone()
            .ok_or_else(|| err(i18n("error.snapshot_sha_missing")))?,
        file_count,
        original_size: result.original_size,
        compressed_size: result.compressed_size,
    })
}

/// 应用保留策略，删除过期快照文件并更新清单
pub fn apply_retention(repo: &Path, policy: RetentionPolicy) -> Result<Vec<SnapshotId>> {
    let mut manifest = BackupManifest::load(repo)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut removed = Vec::new();
    let keep_ids: std::collections::HashSet<String> = match policy {
        RetentionPolicy::KeepAll => {
            return Ok(removed);
        }
        RetentionPolicy::KeepLatest(n) => manifest
            .snapshots
            .iter()
            .rev()
            .take(n)
            .map(|s| s.id.0.clone())
            .collect(),
        RetentionPolicy::KeepDays(days) => manifest
            .snapshots
            .iter()
            .filter(|s| now.saturating_sub(s.created_at) <= days * 86400)
            .map(|s| s.id.0.clone())
            .collect(),
    };

    let mut to_remove_paths = Vec::new();
    let mut kept = Vec::new();
    for snap in manifest.snapshots.drain(..) {
        if keep_ids.contains(&snap.id.0) {
            kept.push(snap);
        } else {
            to_remove_paths.push(snap.archive_path.clone());
            removed.push(snap.id);
        }
    }
    manifest.snapshots = kept;

    // Save manifest FIRST, then delete files, so manifest stays consistent
    // even if a file delete fails
    manifest.save(repo)?;

    for path in to_remove_paths {
        let _ = fs::remove_file(path);
    }
    Ok(removed)
}

/// 校验快照 archive 的 SHA-256
pub fn verify_snapshot(meta: &SnapshotMeta) -> Result<bool> {
    let actual = sha256_file(Path::new(&meta.archive_path))?;
    Ok(actual == meta.sha256)
}
