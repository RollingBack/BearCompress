use crate::crypto::ArchiveCrypto;
use crate::analysis::{analyze_path, collect_entries, format_size, FileAnalysis};
use crate::cancel::CancelToken;
use crate::error::{err, Result};
use crate::i18n_message::{i18n, i18n1, i18n2, i18n6, I18nMessage};
use crate::format::ArchiveFormat;
use crate::progress::{Progress, ProgressReporter};
use crate::strategy::CompressionStrategy;
use flate2::write::GzEncoder;
use flate2::Compression;
use sevenz_rust::SevenZWriter;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;
use xz2::write::XzEncoder;

#[derive(Debug, Clone)]
pub struct CompressRequest {
    pub source: PathBuf,
    pub output: PathBuf,
    pub format: ArchiveFormat,
    pub strategy: CompressionStrategy,
    /// 若已分析过路径，传入可避免重复扫描
    pub analysis: Option<FileAnalysis>,
    /// 预收集的条目路径，避免压缩时二次 WalkDir
    pub entry_paths: Option<Vec<PathBuf>>,
    pub cancel: Option<CancelToken>,
    /// 为 true 时在写入输出文件时同步计算 SHA-256，避免压缩后再读一遍
    pub compute_output_sha256: bool,
    /// When set, encrypts ZIP / 7Z output (ignored for other formats).
    pub crypto: Option<ArchiveCrypto>,
    /// Skip known system junk (Thumbs.db, __pycache__, .git, node_modules, etc.).
    pub exclude_junk: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CompressResult {
    pub output_path: PathBuf,
    pub format: ArchiveFormat,
    pub original_size: u64,
    pub compressed_size: u64,
    pub ratio_percent: f64,
    pub duration_secs: f64,
    /// 当 `compute_output_sha256` 为 true 时填充
    pub sha256: Option<String>,
}

impl CompressResult {
    pub fn summary_message(&self) -> I18nMessage {
        i18n6(
            "result.compress_summary",
            self.output_path.display().to_string(),
            self.format.label().to_string(),
            format_size(self.original_size),
            format_size(self.compressed_size),
            format!("{:.1}", self.ratio_percent),
            format!("{:.2}", self.duration_secs),
        )
    }

    /// English CLI fallback (not localized).
    pub fn summary(&self) -> String {
        format!(
            "Output: {}\nFormat: {}\nOriginal: {}\nCompressed: {}\nRatio: {:.1}%\nTime: {:.2}s",
            self.output_path.display(),
            self.format.label(),
            format_size(self.original_size),
            format_size(self.compressed_size),
            self.ratio_percent,
            self.duration_secs
        )
    }
}

pub fn compress(
    request: CompressRequest,
    progress: &mut dyn ProgressReporter,
) -> Result<CompressResult> {
    reset_operation_start();

    let source = &request.source;
    let output = &request.output;

    if !source.exists() {
        return Err(err(i18n1("error.source_not_found", source.display().to_string())));
    }

    let file_analysis = match &request.analysis {
        Some(a) => a.clone(),
        None => analyze_path(source)?,
    };

    let format = ArchiveFormat::from_output_path(output).unwrap_or(request.format);
    crate::disk::check_compress_disk_space(&file_analysis, output, format)?;

    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| err(i18n1("error.output_dir_create", e.to_string())))?;
    }

    let start_time = Instant::now();
    if request
        .crypto
        .as_ref()
        .is_some_and(ArchiveCrypto::is_enabled)
        && !matches!(format, ArchiveFormat::Zip | ArchiveFormat::SevenZ)
    {
        return Err(err(i18n("error.encryption_format_unsupported")));
    }
    let crypto = request.crypto.as_ref();
    let cancel = request.cancel.as_ref();
    let entries = request.entry_paths.or_else(|| {
        if file_analysis.is_single_file {
            None
        } else {
            Some(crate::junk::collect_entries_filtered(source, request.exclude_junk))
        }
    });

    let compute_hash = request.compute_output_sha256;
    let mut output_sha256: Option<String> = None;

    let compress_result = match format {
        ArchiveFormat::SevenZ => {
            // 优先使用 7-Zip CLI（兼容 Win11 libarchive）
            if should_use_7z_cli() {
                compress_7z_cli(progress, source, output, &request.strategy, cancel, crypto)
            } else if file_analysis.is_single_file {
                compress_7z_single(progress, source, output, &request.strategy, cancel, crypto)
            } else {
                compress_7z_dir(
                    progress,
                    source,
                    output,
                    entries.as_deref(),
                    &request.strategy,
                    cancel,
                    crypto,
                )
            }
        }
        ArchiveFormat::Zip => {
            compress_zip(
                progress,
                source,
                output,
                entries.as_deref(),
                &request.strategy,
                cancel,
                crypto,
            )
        }
        ArchiveFormat::Tar => {
            compress_tar(progress, source, output, None, &request.strategy, cancel)
        }
        ArchiveFormat::TarGz => {
            compress_tar(progress, source, output, Some("gz"), &request.strategy, cancel)
        }
        ArchiveFormat::TarXz => {
            compress_tar(progress, source, output, Some("xz"), &request.strategy, cancel)
        }
        ArchiveFormat::Zstd => compress_zstd(
            progress,
            source,
            output,
            file_analysis.is_single_file,
            &request.strategy,
            cancel,
            entries.as_deref(),
            compute_hash.then_some(&mut output_sha256),
        ),
        ArchiveFormat::Bzip2 => compress_bzip2(
            progress,
            source,
            output,
            &request.strategy,
            cancel,
        ),
    };

    if let Err(e) = compress_result {
        cleanup_partial_compress(output, format);
        return Err(e);
    }

    if let Some(token) = cancel {
        if token.is_cancelled() {
            cleanup_partial_compress(output, format);
            return Err(err(i18n("error.cancelled")));
        }
    }

    let duration = start_time.elapsed();
    let output_size = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
    let ratio_percent = if file_analysis.total_size > 0 {
        (output_size as f64 / file_analysis.total_size as f64) * 100.0
    } else {
        100.0
    };

    Ok(CompressResult {
        output_path: output.clone(),
        format,
        original_size: file_analysis.total_size,
        compressed_size: output_size,
        ratio_percent,
        duration_secs: duration.as_secs_f64(),
        sha256: output_sha256,
    })
}

use std::sync::Mutex;
static OPERATION_START: Mutex<Option<Instant>> = Mutex::new(None);

/// 重置操作计时器（在每个新操作开始时调用）
pub fn reset_operation_start() {
    if let Ok(mut guard) = OPERATION_START.lock() {
        *guard = Some(Instant::now());
    }
}

fn report(
    progress: &mut dyn ProgressReporter,
    current: usize,
    total: usize,
    message: crate::i18n_message::I18nMessage,
    is_indeterminate: bool,
) {
    let started_at = OPERATION_START.lock().ok().and_then(|g| g.clone());
    let mut p = Progress::new(current, total, message, is_indeterminate);
    p.started_at = started_at;
    progress.report(p);
}

fn check_control(token: Option<&CancelToken>, at_boundary: bool) -> Result<()> {
    if let Some(t) = token {
        if at_boundary {
            t.check()?;
        } else {
            t.check_cancel_only()?;
        }
    }
    Ok(())
}

/// 目录 `.tar.zst` 压缩时的中间 TAR 路径（与 `compress_zstd_directory` 一致）
fn zstd_temp_tar_path(output: &Path) -> PathBuf {
    output.with_extension("bc_tmp.tar")
}

fn cleanup_partial_compress(output: &Path, format: ArchiveFormat) {
    let _ = std::fs::remove_file(output);
    if format == ArchiveFormat::Zstd {
        let _ = std::fs::remove_file(zstd_temp_tar_path(output));
    }
}

fn set_7z_content_methods(
    writer: &mut SevenZWriter<File>,
    strategy: &CompressionStrategy,
    crypto: Option<&ArchiveCrypto>,
) -> Result<()> {
    let level = strategy.compression_level.clamp(0, 9) as u32;
    let lzma: sevenz_rust::SevenZMethodConfiguration =
        sevenz_rust::lzma::LZMA2Options::with_preset(level).into();
    if let Some(c) = crypto.filter(|c| c.is_enabled()) {
        let pwd = c
            .effective_password_str()?
            .ok_or_else(|| err(i18n("error.password_required")))?;
        writer.set_content_methods(vec![
            sevenz_rust::AesEncoderOptions::new(sevenz_rust::Password::from(
                pwd.as_str(),
            ))
            .into(),
            lzma,
        ]);
    } else {
        writer.set_content_methods(vec![lzma]);
    }
    Ok(())
}

fn compress_7z_single(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    crypto: Option<&ArchiveCrypto>,
) -> Result<()> {
    check_control(cancel, true)?;

    let file_len = source
        .metadata()
        .map(|m| m.len())
        .unwrap_or(0);

    report(
        progress,
        0,
        100,
        i18n2(
            "progress.preparing_7z_compress",
            strategy.compression_level.to_string(),
            source.display().to_string(),
        ),
        false,
    );
    let mut writer = SevenZWriter::create(output)
        .map_err(|e| err(i18n1("error.seven_z_create", e.to_string())))?;
    set_7z_content_methods(&mut writer, strategy, crypto)?;

    // Wrap the file reader to report progress during compression
    let file = File::open(source)
        .map_err(|e| err(i18n1("error.file_read", e.to_string())))?;
    let progress_reader = ProgressReader {
        inner: BufReader::new(file),
        total: file_len,
        read: 0,
        progress,
        last_reported_pct: 0u32,
    };
    let entry_name = source
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| source.to_string_lossy().to_string());
    writer
        .push_archive_entry(
            sevenz_rust::SevenZArchiveEntry::from_path(source, entry_name),
            Some(progress_reader),
        )
        .map_err(|e| err(i18n1("error.seven_z_add_file", e.to_string())))?;

    let encrypting = crypto.is_some_and(|c| c.is_enabled());
    if encrypting {
        report(progress, 95, 100, i18n("progress.encrypting_7z"), true);
    } else {
        report(progress, 95, 100, i18n("progress.finishing_write"), false);
    }
    check_control(cancel, false)?;
    writer
        .finish()
        .map_err(|e| err(i18n1("error.compress_failed", e.to_string())))?;
    report(progress, 100, 100, i18n("progress.seven_z_complete"), false);
    Ok(())
}

/// Wraps a `Read` to call `progress.report()` as bytes are consumed.
struct ProgressReader<'a> {
    inner: BufReader<File>,
    total: u64,
    read: u64,
    progress: &'a mut dyn ProgressReporter,
    last_reported_pct: u32,
}

impl<'a> Read for ProgressReader<'a> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        if self.total > 0 {
            let pct = ((self.read * 100) / self.total).min(90) as u32;
            if pct > self.last_reported_pct {
                self.last_reported_pct = pct;
                let pct_usize = pct as usize;
                self.progress.report(Progress::new(
                    pct_usize, 100,
                    i18n("progress.compress_encoding"),
                    false,
                ));
            }
        }
        Ok(n)
    }
}

fn compress_7z_dir(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    pre_entries: Option<&[PathBuf]>,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    crypto: Option<&ArchiveCrypto>,
) -> Result<()> {
    let entries: Vec<PathBuf> = match pre_entries {
        Some(e) => e.to_vec(),
        None => collect_entries(source),
    };

    let total = entries.len().max(1);

    let mut writer =
        SevenZWriter::create(output).map_err(|e| err(i18n1("error.seven_z_create", e.to_string())))?;
    set_7z_content_methods(&mut writer, strategy, crypto)?;

    for (i, path) in entries.iter().enumerate() {
        check_control(cancel, true)?;
        let rel = path
            .strip_prefix(source)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let label = if path.is_dir() {
            format!("{}/", rel)
        } else {
            rel.to_string()
        };
        report(
            progress,
            i + 1,
            total,
            i18n1("progress.adding_7z", label),
            false,
        );
        writer
            .push_source_path(path, |_| true)
            .map_err(|e| {
                err(i18n2(
                    "error.seven_z_add_path",
                    path.display().to_string(),
                    e.to_string(),
                ))
            })?;
    }
    let encrypting = crypto.is_some_and(|c| c.is_enabled());
    if encrypting {
        report(progress, 90, 100, i18n("progress.encrypting_7z"), true);
    } else {
        report(progress, 90, 100, i18n("progress.finishing_write"), false);
    }
    check_control(cancel, false)?;
    writer.finish().map_err(|e| err(i18n1("error.compress_failed", e.to_string())))?;
    report(progress, 100, 100, i18n("progress.done"), false);
    Ok(())
}

fn compress_zip(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    pre_entries: Option<&[PathBuf]>,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    crypto: Option<&ArchiveCrypto>,
) -> Result<()> {
    let entries: Vec<PathBuf> = match pre_entries {
        Some(e) => e.to_vec(),
        None => collect_entries(source),
    };
    let total = entries.len();

    let file = File::create(output).map_err(|e| err(i18n1("error.file_create", e.to_string())))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);
    let mut zip = zip::ZipWriter::new(writer);

    let method = if strategy.compression_level > 0 {
        zip::CompressionMethod::Deflated
    } else {
        zip::CompressionMethod::Stored
    };

    let pwd_string = crypto
        .filter(|c| c.is_enabled())
        .map(|c| c.effective_password_str())
        .transpose()?
        .flatten();

    let base_options = zip::write::SimpleFileOptions::default()
        .compression_method(method)
        .compression_level(Some(strategy.tier.zip_level() as i64))
        .unix_permissions(0o755);

    let prefix = source.parent().unwrap_or(Path::new(""));

    for (i, path) in entries.iter().enumerate() {
        check_control(cancel, true)?;
        let name = path.strip_prefix(prefix).map_err(|_| {
            err(i18n1(
                "error.io",
                format!("无法确定相对路径: {}", path.display()),
            ))
        })?;
        let name_str = name.to_str().unwrap_or("").replace('\\', "/");
        report(
            progress,
            i + 1,
            total,
            i18n1("progress.adding_zip", name_str.to_string()),
            false,
        );

        if path.is_file() {
            let options = if let Some(ref p) = pwd_string {
                base_options.with_aes_encryption(zip::AesMode::Aes256, p)
            } else {
                base_options
            };
            zip.start_file(name_str, options)
                .map_err(|e| err(i18n1("error.zip", e.to_string())))?;
            let mut f = std::io::BufReader::with_capacity(
                1024 * 1024,
                File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?,
            );
            std::io::copy(&mut f, &mut zip)
                .map_err(|e| err(i18n1("error.copy_data", e.to_string())))?;
        } else if !name.as_os_str().is_empty() {
            let options = if let Some(ref p) = pwd_string {
                base_options.with_aes_encryption(zip::AesMode::Aes256, p)
            } else {
                base_options
            };
            zip.add_directory(name_str, options)
                .map_err(|e| err(i18n1("error.zip", e.to_string())))?;
        }
    }
    zip.finish().map_err(|e| err(i18n1("error.zip_finish", e.to_string())))?;
    Ok(())
}

fn append_tar_source(tar: &mut tar::Builder<impl std::io::Write>, top: &str, source: &Path) -> Result<()> {
    if source.is_file() {
        tar.append_path_with_name(source, top)
            .map_err(|e| err(i18n1("error.tar_add_file", e.to_string())))?;
    } else {
        tar.append_dir_all(top, source)
            .map_err(|e| err(i18n1("error.tar_add_dir", e.to_string())))?;
    }
    Ok(())
}

fn compress_tar(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    filter: Option<&str>,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
) -> Result<()> {
    check_control(cancel, true)?;
    report(progress, 0, 100, i18n("progress.starting_tar"), false);
    let file = File::create(output).map_err(|e| err(i18n1("error.file_create", e.to_string())))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);

    let top = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| err(i18n1("error.source_name", source.display().to_string())))?;

    match filter {
        Some("gz") => {
            report(progress, 10, 100, i18n("progress.gzip_encoding"), false);
            let level = match strategy.compression_level {
                0 => Compression::none(),
                1..=3 => Compression::fast(),
                7..=9 => Compression::best(),
                _ => Compression::default(),
            };
            let enc = GzEncoder::new(writer, level);
            let mut tar = tar::Builder::new(enc);
            append_tar_source(&mut tar, top, source)?;
            report(progress, 90, 100, i18n("progress.finishing_write"), false);
            tar.finish().map_err(|e| err(i18n1("error.tar_gz_finish", e.to_string())))?;
        }
        Some("xz") => {
            report(progress, 10, 100, i18n("progress.xz_encoding"), false);
            let level = strategy.compression_level.clamp(0, 9) as u32;
            let enc = XzEncoder::new(writer, level);
            let mut tar = tar::Builder::new(enc);
            append_tar_source(&mut tar, top, source)?;
            report(progress, 90, 100, i18n("progress.finishing_write"), false);
            tar.finish().map_err(|e| err(i18n1("error.tar_xz_finish", e.to_string())))?;
        }
        _ => {
            let mut tar = tar::Builder::new(writer);
            append_tar_source(&mut tar, top, source)?;
            tar.finish().map_err(|e| err(i18n1("error.tar_finish", e.to_string())))?;
        }
    }
    report(progress, 100, 100, i18n("progress.compress_complete"), false);
    Ok(())
}

struct HashingWriter<W: Write> {
    inner: W,
    hasher: Sha256,
}

impl<W: Write> HashingWriter<W> {
    fn new(inner: W) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
        }
    }

    fn finish(self) -> (W, String) {
        (self.inner, self.hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
    }
}

impl<W: Write> Write for HashingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn compress_zstd(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    is_single_file: bool,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    pre_entries: Option<&[PathBuf]>,
    hash_out: Option<&mut Option<String>>,
) -> Result<()> {
    if !is_single_file {
        return compress_zstd_directory(
            progress,
            source,
            output,
            pre_entries,
            strategy,
            cancel,
            hash_out,
        );
    }

    zstd_compress_file(
        progress,
        source,
        output,
        strategy,
        cancel,
        5,
        100,
        hash_out,
    )
}

/// 目录 ZSTD：先写临时 TAR（逐文件进度），再多线程 ZSTD 压缩（PERF-05）
fn compress_zstd_directory(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    pre_entries: Option<&[PathBuf]>,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    hash_out: Option<&mut Option<String>>,
) -> Result<()> {
    check_control(cancel, true)?;
    let level = strategy.zstd_level;
    report(
        progress,
        5,
        100,
        i18n2("progress.starting_dir_zstd", level.to_string(), strategy.threads.to_string()),
        false,
    );

    let temp_tar = zstd_temp_tar_path(output);
    let compress_result = (|| {
        build_tar_from_source(
            progress,
            source,
            &temp_tar,
            pre_entries,
            cancel,
            5,
            45,
        )?;

        report(
            progress,
            50,
            100,
            i18n1("progress.multithread_zstd", strategy.threads.to_string()),
            false,
        );
        zstd_compress_file(
            progress,
            &temp_tar,
            output,
            strategy,
            cancel,
            50,
            95,
            hash_out,
        )
    })();

    let _ = std::fs::remove_file(&temp_tar);
    compress_result?;
    report(progress, 100, 100, i18n("progress.compress_complete"), false);
    Ok(())
}

fn build_tar_from_source(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    tar_path: &Path,
    pre_entries: Option<&[PathBuf]>,
    cancel: Option<&CancelToken>,
    pct_start: usize,
    pct_end: usize,
) -> Result<()> {
    let top = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| err(i18n1("error.source_name", source.display().to_string())))?;

    if source.is_file() {
        let file = File::create(tar_path).map_err(|e| err(i18n1("error.tar_create", e.to_string())))?;
        let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);
        let mut tar = tar::Builder::new(writer);
        tar.append_path_with_name(source, top)
            .map_err(|e| err(i18n1("error.tar_add_file", e.to_string())))?;
        tar.finish().map_err(|e| err(i18n1("error.tar_finish", e.to_string())))?;
        return Ok(());
    }

    let entries: Vec<PathBuf> = match pre_entries {
        Some(e) => e.to_vec(),
        None => collect_entries(source),
    };
    let file_paths: Vec<&Path> = entries
        .iter()
        .filter(|p| p.is_file())
        .map(|p| p.as_path())
        .collect();
    let total = file_paths.len().max(1);

    let file = File::create(tar_path).map_err(|e| err(i18n1("error.tar_create", e.to_string())))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);
    let mut tar = tar::Builder::new(writer);

    for (i, path) in file_paths.iter().enumerate() {
        check_control(cancel, true)?;
        let rel = path
            .strip_prefix(source)
            .map_err(|_| {
                err(i18n1(
                    "error.io",
                    format!("无法确定相对路径: {}", path.display()),
                ))
            })?
            .to_string_lossy()
            .replace('\\', "/");
        let name = format!("{top}/{rel}");
        tar.append_path_with_name(path, &name)
            .map_err(|e| err(i18n2("error.tar_add_path", path.display().to_string(), e.to_string())))?;
        let pct = pct_start + (i + 1) * (pct_end - pct_start) / total;
        report(
            progress,
            pct,
            100,
            i18n1("progress.packaging_tar", rel.to_string()),
            false,
        );
    }

    tar.finish().map_err(|e| err(i18n1("error.tar_finish", e.to_string())))?;
    Ok(())
}

fn zstd_compress_file(
    progress: &mut dyn ProgressReporter,
    input: &Path,
    output: &Path,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    pct_start: usize,
    pct_end: usize,
    hash_out: Option<&mut Option<String>>,
) -> Result<()> {
    let level = strategy.zstd_level;

    if let Some(slot) = hash_out {
        let out_file = File::create(output).map_err(|e| err(i18n1("error.file_create", e.to_string())))?;
        let hashed = HashingWriter::new(out_file);
        let buf = std::io::BufWriter::with_capacity(1024 * 1024, hashed);
        let mut encoder = zstd::stream::write::Encoder::new(buf, level)
            .map_err(|e| err(i18n1("error.zstd_encoder", e.to_string())))?;
        if strategy.threads > 1 {
            encoder
                .multithread(strategy.threads as u32)
                .map_err(|e| err(i18n1("error.zstd_mt", e.to_string())))?;
        }
        zstd_copy_input(
            progress,
            input,
            &mut encoder,
            cancel,
            pct_start,
            pct_end,
        )?;
        let buf = encoder
            .finish()
            .map_err(|e| err(i18n1("error.zstd_finish", e.to_string())))?;
        let hashed = buf
            .into_inner()
            .map_err(|e| err(i18n1("error.zstd_finish", e.to_string())))?;
        let (_file, hash) = hashed.finish();
        *slot = Some(hash);
        return Ok(());
    }

    let out_file = File::create(output).map_err(|e| err(i18n1("error.file_create", e.to_string())))?;
    let buf = std::io::BufWriter::with_capacity(1024 * 1024, out_file);
    let mut encoder = zstd::stream::write::Encoder::new(buf, level)
        .map_err(|e| err(i18n1("error.zstd_encoder", e.to_string())))?;

    if strategy.threads > 1 {
        encoder
            .multithread(strategy.threads as u32)
            .map_err(|e| err(i18n1("error.zstd_mt", e.to_string())))?;
    }

    zstd_copy_input(
        progress,
        input,
        &mut encoder,
        cancel,
        pct_start,
        pct_end,
    )?;
    encoder
        .finish()
        .map_err(|e| err(i18n1("error.zstd_finish", e.to_string())))?;
    Ok(())
}

fn zstd_copy_input<W: Write>(
    progress: &mut dyn ProgressReporter,
    input: &Path,
    encoder: &mut zstd::stream::write::Encoder<'_, W>,
    cancel: Option<&CancelToken>,
    pct_start: usize,
    pct_end: usize,
) -> Result<()> {
    let total_size = std::fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    let mut input_file = BufReader::with_capacity(
        1024 * 1024,
        File::open(input).map_err(|e| err(i18n1("error.file_open", e.to_string())))?,
    );
    // Heap: a 1 MiB stack array overflows the default (~1 MiB) worker-thread stack.
    let mut read_buf = vec![0u8; 1024 * 1024];
    let mut written = 0u64;

    loop {
        check_control(cancel, false)?;
        let n = input_file
            .read(&mut read_buf)
            .map_err(|e| err(i18n1("error.read", e.to_string())))?;
        if n == 0 {
            break;
        }
        encoder
            .write_all(&read_buf[..n])
            .map_err(|e| err(i18n1("error.zstd_write", e.to_string())))?;
        written += n as u64;
        if total_size > 0 {
            let pct = pct_start + (written as usize * (pct_end - pct_start) / total_size as usize);
            report(progress, pct.min(pct_end), 100, i18n("progress.zstd_encoding"), false);
        }
    }
    Ok(())
}

// ── 7-Zip CLI backend ────────────────────────────────────────────
//
// Windows 11 内置的 libarchive 无法解析 sevenz-rust 输出的 .7z 文件。
// 但 7-Zip 官方 CLI 的输出与 Win11 完全兼容。
//
// BearCompress 内置了 7z.exe + 7z.dll（~2.5 MB），在构建时由 build.rs
// 复制到可执行文件旁边的 7z/ 目录。用户无需安装 7-Zip。

/// 尝试查找 7-Zip 可执行文件路径。
///
/// 搜索顺序：
/// 1. 环境变量 `SEVENZ_EXE`
/// 2. 内置 7z（`{exe_dir}/7z/7z.exe`）— build.rs 负责复制
/// 3. 系统安装路径（`C:\Program Files\7-Zip\7z.exe` 等）
fn find_7z_exe() -> Option<PathBuf> {
    // 1. 环境变量覆盖
    if let Ok(path) = std::env::var("SEVENZ_EXE") {
        let p = PathBuf::from(&path);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. 内置 7z（与可执行文件同目录下的 7z/ 子目录）
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let bundled = exe_dir.join("7z").join("7z.exe");
            if bundled.is_file() {
                return Some(bundled);
            }
        }
    }

    // 3. 系统安装路径
    let candidates = [
        r"C:\Program Files\7-Zip\7z.exe",
        r"C:\Program Files (x86)\7-Zip\7z.exe",
    ];
    for c in &candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }

    None
}

/// BZip2 单文件压缩。
fn compress_bzip2(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
) -> Result<()> {
    use bzip2::write::BzEncoder;

    check_control(cancel, true)?;

    let level = match strategy.compression_level {
        0 => bzip2::Compression::fast(),
        1 => bzip2::Compression::fast(),
        2..=5 => bzip2::Compression::new(5),
        6..=8 => bzip2::Compression::new(8),
        _ => bzip2::Compression::best(),
    };

    report(
        progress,
        10,
        100,
        i18n("progress.compressing_bzip2"),
        false,
    );

    let src_file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let src_meta = src_file.metadata().map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?;
    let src_len = src_meta.len() as f64;

    let out_file = File::create(output).map_err(|e| err(i18n1("error.file_create", e.to_string())))?;
    let buf = std::io::BufWriter::with_capacity(1024 * 1024, out_file);
    let mut encoder = BzEncoder::new(buf, level);

    let mut reader = std::io::BufReader::with_capacity(1024 * 1024, src_file);
    // Heap: same stack-overflow reason as `zstd_copy_input`.
    let mut buf = vec![0u8; 1024 * 1024];
    let mut written: u64 = 0;

    loop {
        check_control(cancel, false)?;
        let n = reader.read(&mut buf).map_err(|e| err(i18n1("error.read", e.to_string())))?;
        if n == 0 {
            break;
        }
        encoder.write_all(&buf[..n]).map_err(|e| err(i18n1("error.file_write", e.to_string())))?;
        written += n as u64;
        if src_len > 0.0 {
            let pct = 10 + ((written as f64 / src_len) * 85.0) as usize;
            if pct > 10 {
                report(
                    progress,
                    pct.min(95),
                    100,
                    i18n("progress.compress_encoding"),
                    false,
                );
            }
        }
    }

    encoder.finish().map_err(|e| err(i18n1("error.file_write", e.to_string())))?;

    report(progress, 100, 100, i18n("progress.compress_complete"), false);
    Ok(())
}

/// 使用 7-Zip CLI 进行压缩。
fn compress_7z_cli(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
    crypto: Option<&ArchiveCrypto>,
) -> Result<()> {
    let exe = find_7z_exe()
        .ok_or_else(|| err(i18n("error.seven_z_not_found")))?;

    check_control(cancel, true)?;

    let level = strategy.compression_level.clamp(0, 9);
    let mut cmd = Command::new(&exe);
    cmd.arg("a")
        .arg("-t7z")
        .arg(format!("-mx{}", level))
        .arg("-bsp1")                     // 进度输出到 stdout
        .arg("-bse1")                     // 错误输出到 stderr
        .arg(output)
        .arg(source)
        .stdin(Stdio::piped())            // 密码通过 stdin 传递（避免注入）
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // 密码通过 stdin 传递（-p- 表示从 stdin 读取），避免密码出现在进程命令行参数中
    let mut pwd_holder: Option<String> = None;
    if let Some(c) = crypto.filter(|c| c.is_enabled()) {
        pwd_holder = c.effective_password_str()?;
        if let Some(ref _p) = pwd_holder {
            cmd.arg("-p-");
            if c.encrypt_header {
                cmd.arg("-mhe=on");
            }
        }
    }

    report(
        progress,
        0,
        100,
        i18n2(
            "progress.starting_7z_cli",
            level.to_string(),
            source.display().to_string(),
        ),
        false,
    );

    let mut child = spawn_no_window(cmd)
        .map_err(|e| err(i18n1("error.seven_z_spawn", e.to_string())))?;

    // 通过 stdin 写入密码（7z 在 -p- 模式下从 stdin 读取密码）
    if let Some(ref pwd) = pwd_holder {
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = stdin.write_all(pwd.as_bytes());
            let _ = stdin.flush();
        }
    }

    // 读取 stderr 中的进度行
    let stderr = child.stderr.take()
        .ok_or_else(|| err(i18n("error.seven_z_no_stderr")))?;
    let reader = BufReader::new(stderr);
    let mut last_pct: usize = 0;
    let mut progress_lines = Vec::new();

    for line_result in reader.lines() {
        let line = line_result.unwrap_or_default();
        let trimmed = line.trim();
        if let Some(pct_str) = trimmed.strip_suffix('%') {
            if let Ok(pct) = pct_str.trim().parse::<usize>() {
                if pct > last_pct {
                    last_pct = pct;
                    report(
                        progress,
                        pct.min(95),
                        100,
                        i18n("progress.compress_encoding"),
                        false,
                    );
                }
            }
        }
        progress_lines.push(line);
        if cancel.map(|c| c.is_cancelled()).unwrap_or(false) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err(i18n("error.cancelled")));
        }
    }

    // 等待子进程结束，取消时主动 kill
    loop {
        if cancel.map(|c| c.is_cancelled()).unwrap_or(false) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err(i18n("error.cancelled")));
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    let stderr_output = progress_lines.join("\n");
                    return Err(err(i18n2(
                        "error.seven_z_failed",
                        status.to_string(),
                        stderr_output,
                    )));
                }
                break;
            }
            Ok(None) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => {
                return Err(err(i18n1("error.seven_z_wait", e.to_string())));
            }
        }
    }

    report(progress, 100, 100, i18n("progress.compress_complete"), false);
    Ok(())
}

/// 检查是否应使用 7-Zip CLI 进行 .7z 压缩。
fn should_use_7z_cli() -> bool {
    cfg!(windows) && find_7z_exe().is_some()
}

/// 在 Windows 上以 CREATE_NO_WINDOW 标志启动进程，避免弹出命令行窗口。
/// CREATE_NO_WINDOW = 0x08000000
#[cfg(windows)]
fn spawn_no_window(mut cmd: Command) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x08000000);
    cmd.spawn()
}
