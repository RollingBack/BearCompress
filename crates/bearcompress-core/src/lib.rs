//! # bearcompress-core
//!
//! 压缩/解压核心库 — ZSTD 优先、硬件感知三档策略、Rayon 并行扫描。
//! 可用于桌面压缩工具、备份软件、CLI 等场景，不依赖 Tauri / GUI。
//!
//! ## 快速上手（备份场景）
//!
//! ```no_run
//! use std::path::Path;
//! use bearcompress_core::{
//!     analyze_path, compress, decompress, get_hardware_info,
//!     determine_compression_strategy, resolve_output_path,
//!     ArchiveFormat, CompressRequest, DecompressRequest, FnProgress,
//!     NoopProgress, Progress, TierPreference,
//! };
//!
//! let source = Path::new("/data/projects");
//! let hw = get_hardware_info();
//! let analysis = analyze_path(source).unwrap();
//! let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
//! let output = resolve_output_path(source, None, true, Some(ArchiveFormat::Zstd)).unwrap();
//!
//! let mut progress = FnProgress::new(|p: Progress| {
//!     println!("{}% {}", p.percentage, p.message.key);
//! });
//!
//! let result = compress(
//!     CompressRequest {
//!         source: source.to_path_buf(),
//!         output,
//!         format: ArchiveFormat::Zstd,
//!         strategy,
//!         analysis: Some(analysis),
//!         entry_paths: None,
//!         cancel: None,
//!         compute_output_sha256: false,
//!         crypto: None,
//!         exclude_junk: false,
//!     },
//!     &mut progress,
//! ).unwrap();
//!
//! println!("{:?}", result.summary_message());
//! ```

pub mod analysis;
pub mod backup;
pub mod cancel;
pub mod compress;
pub mod decompress;
pub mod error;
pub mod crypto;
pub mod disk;
pub mod format;
pub mod hardware;
pub mod i18n_message;
pub mod junk;
pub mod path;
pub mod progress;
pub mod strategy;

pub use analysis::{
    analyze_path, collect_entries, format_size, FileAnalysis,
};
pub use backup::{
    apply_retention, create_snapshot, sha256_file, verify_snapshot, BackupManifest,
    RetentionPolicy, SnapshotId, SnapshotMeta,
};
pub use cancel::CancelToken;
pub use crypto::{archive_supports_password, detect_archive_encryption, ArchiveCrypto};
pub use compress::{compress, CompressRequest, CompressResult};
pub use decompress::{decompress, DecompressRequest, DecompressResult, verify_archive, VerificationResult};
pub use error::{err, ArchiveError, Result};
pub use i18n_message::{i18n, i18n1, i18n2, i18n3, i18n4, i18n5, i18n6, I18nMessage};
pub use format::{detect_archive_type, ArchiveFormat};
pub use hardware::{get_hardware_info, is_system_heavily_loaded, HardwareInfo};
pub use junk::{collect_entries_filtered, is_junk};
pub use path::{is_path_within_base, next_unique_path, normalize_path, resolve_output_path, resolve_safe_child_path, strip_archive_suffix};
pub use progress::{FnProgress, NoopProgress, Progress, ProgressReporter};
pub use strategy::{
    determine_compression_strategy, determine_decompression_strategy,
    generate_strategy_report, CompressionStrategy, CompressionTier, DecompressionStrategy,
    StrategyReport, TierPreference,
};
