use crate::analysis::{analyze_path, collect_entries, format_size, FileAnalysis};
use crate::cancel::CancelToken;
use crate::error::{msg, Result};
use crate::format::ArchiveFormat;
use crate::progress::{Progress, ProgressReporter};
use crate::strategy::CompressionStrategy;
use flate2::write::GzEncoder;
use flate2::Compression;
use sevenz_rust::SevenZWriter;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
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
    pub fn summary(&self) -> String {
        format!(
            "压缩完成！\n输出: {}\n格式: {}\n原始大小: {}\n压缩后大小: {}\n压缩率: {:.1}%\n耗时: {:.2}秒",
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
    let source = &request.source;
    let output = &request.output;

    if !source.exists() {
        return Err(msg(format!("源路径不存在: {}", source.display())));
    }

    let file_analysis = match &request.analysis {
        Some(a) => a.clone(),
        None => analyze_path(source)?,
    };

    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| msg(format!("无法创建输出目录: {}", e)))?;
    }

    let start_time = Instant::now();
    let format = ArchiveFormat::from_output_path(output).unwrap_or(request.format);
    let cancel = request.cancel.as_ref();
    let entries = request.entry_paths.or_else(|| {
        if file_analysis.is_single_file {
            None
        } else {
            Some(collect_entries(source))
        }
    });

    let compute_hash = request.compute_output_sha256;
    let mut output_sha256: Option<String> = None;

    let compress_result = match format {
        ArchiveFormat::SevenZ => {
            if file_analysis.is_single_file {
                compress_7z_single(progress, source, output, &request.strategy, cancel)
            } else {
                compress_7z_dir(
                    progress,
                    source,
                    output,
                    entries.as_deref(),
                    &request.strategy,
                    cancel,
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
    };

    if let Err(e) = compress_result {
        cleanup_partial_compress(output, format);
        return Err(e);
    }

    if let Some(token) = cancel {
        if token.is_cancelled() {
            cleanup_partial_compress(output, format);
            return Err(msg("操作已取消"));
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

fn report(
    progress: &mut dyn ProgressReporter,
    current: usize,
    total: usize,
    message: impl Into<String>,
    is_indeterminate: bool,
) {
    progress.report(Progress::new(current, total, message, is_indeterminate));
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

fn compress_7z_single(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
) -> Result<()> {
    check_control(cancel, true)?;
    report(
        progress,
        0,
        1,
        format!(
            "正在准备 7z 压缩 (LZMA2 level {}): {}",
            strategy.compression_level,
            source.display()
        ),
        true,
    );
    let mut writer = SevenZWriter::create(output).map_err(|e| msg(format!("创建 7z 失败: {}", e)))?;
    let level = strategy.compression_level.clamp(0, 9) as u32;
    writer.set_content_methods(vec![
        sevenz_rust::lzma::LZMA2Options::with_preset(level).into(),
    ]);
    writer
        .push_source_path(source, |_| true)
        .map_err(|e| msg(format!("添加文件失败: {}", e)))?;
    writer.finish().map_err(|e| msg(format!("压缩失败: {}", e)))?;
    report(progress, 1, 1, "7z 压缩完成", false);
    Ok(())
}

fn compress_7z_dir(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    pre_entries: Option<&[PathBuf]>,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
) -> Result<()> {
    let entries: Vec<PathBuf> = match pre_entries {
        Some(e) => e.to_vec(),
        None => collect_entries(source),
    };
    let file_paths: Vec<&Path> = entries
        .iter()
        .filter(|p| p.is_file())
        .map(|p| p.as_path())
        .collect();
    let skipped = entries.len().saturating_sub(file_paths.len());
    if skipped > 0 {
        report(
            progress,
            0,
            file_paths.len().max(1),
            format!("警告: 跳过 {} 个非普通文件（符号链接等）", skipped),
            false,
        );
    }
    let total = file_paths.len();

    let mut writer = SevenZWriter::create(output).map_err(|e| msg(format!("创建 7z 失败: {}", e)))?;
    let level = strategy.compression_level.clamp(0, 9) as u32;
    writer.set_content_methods(vec![
        sevenz_rust::lzma::LZMA2Options::with_preset(level).into(),
    ]);

    for (i, path) in file_paths.iter().enumerate() {
        check_control(cancel, true)?;
        let path_display = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        report(
            progress,
            i + 1,
            total,
            format!("正在添加 (7z): {}", path_display),
            false,
        );
        writer
            .push_source_path(path, |_| true)
            .map_err(|e| msg(format!("添加文件 {} 失败: {}", path.display(), e)))?;
    }
    writer.finish().map_err(|e| msg(e.to_string()))?;
    report(progress, 100, 100, "完成", false);
    Ok(())
}

fn compress_zip(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    pre_entries: Option<&[PathBuf]>,
    strategy: &CompressionStrategy,
    cancel: Option<&CancelToken>,
) -> Result<()> {
    let entries: Vec<PathBuf> = match pre_entries {
        Some(e) => e.to_vec(),
        None => collect_entries(source),
    };
    let total = entries.len();

    let file = File::create(output).map_err(|e| msg(format!("创建文件失败: {}", e)))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);
    let mut zip = zip::ZipWriter::new(writer);

    let method = if strategy.compression_level > 0 {
        zip::CompressionMethod::Deflated
    } else {
        zip::CompressionMethod::Stored
    };

    let options = zip::write::SimpleFileOptions::default()
        .compression_method(method)
        .compression_level(Some(strategy.tier.zip_level() as i64))
        .unix_permissions(0o755);

    let prefix = source.parent().unwrap_or(Path::new(""));

    for (i, path) in entries.iter().enumerate() {
        check_control(cancel, true)?;
        let name = path.strip_prefix(prefix).unwrap_or(path);
        let name_str = name.to_str().unwrap_or("").replace('\\', "/");
        report(
            progress,
            i + 1,
            total,
            format!("正在添加 (ZIP): {}", name_str),
            false,
        );

        if path.is_file() {
            zip.start_file(name_str, options)
                .map_err(|e| msg(format!("ZIP 错误: {}", e)))?;
            let mut f = std::io::BufReader::with_capacity(
                1024 * 1024,
                File::open(path).map_err(|e| msg(format!("无法打开文件: {}", e)))?,
            );
            std::io::copy(&mut f, &mut zip)
                .map_err(|e| msg(format!("拷贝数据失败: {}", e)))?;
        } else if !name.as_os_str().is_empty() {
            zip.add_directory(name_str, options)
                .map_err(|e| msg(format!("ZIP 错误: {}", e)))?;
        }
    }
    zip.finish().map_err(|e| msg(format!("ZIP 完成失败: {}", e)))?;
    Ok(())
}

fn append_tar_source(tar: &mut tar::Builder<impl std::io::Write>, top: &str, source: &Path) -> Result<()> {
    if source.is_file() {
        tar.append_path_with_name(source, top)
            .map_err(|e| msg(format!("TAR 添加文件失败: {}", e)))?;
    } else {
        tar.append_dir_all(top, source)
            .map_err(|e| msg(format!("TAR 添加目录失败: {}", e)))?;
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
    report(progress, 0, 100, "正在启动 TAR 压缩...", false);
    let file = File::create(output).map_err(|e| msg(format!("创建文件失败: {}", e)))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);

    let top = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| msg(format!("无法获取源路径名: {}", source.display())))?;

    match filter {
        Some("gz") => {
            report(progress, 10, 100, "正在进行 GZIP 编码...", false);
            let level = match strategy.compression_level {
                0 => Compression::none(),
                1..=3 => Compression::fast(),
                7..=9 => Compression::best(),
                _ => Compression::default(),
            };
            let enc = GzEncoder::new(writer, level);
            let mut tar = tar::Builder::new(enc);
            append_tar_source(&mut tar, top, source)?;
            report(progress, 90, 100, "正在完成写入...", false);
            tar.finish().map_err(|e| msg(format!("TAR.GZ 完成失败: {}", e)))?;
        }
        Some("xz") => {
            report(progress, 10, 100, "正在进行 XZ 编码...", false);
            let level = strategy.compression_level.clamp(0, 9) as u32;
            let enc = XzEncoder::new(writer, level);
            let mut tar = tar::Builder::new(enc);
            append_tar_source(&mut tar, top, source)?;
            report(progress, 90, 100, "正在完成写入...", false);
            tar.finish().map_err(|e| msg(format!("TAR.XZ 完成失败: {}", e)))?;
        }
        _ => {
            let mut tar = tar::Builder::new(writer);
            append_tar_source(&mut tar, top, source)?;
            tar.finish().map_err(|e| msg(format!("TAR 完成失败: {}", e)))?;
        }
    }
    report(progress, 100, 100, "压缩完成", false);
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
        (self.inner, format!("{:x}", self.hasher.finalize()))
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
        format!("正在启动目录 ZSTD (level {}, {} 线程)...", level, strategy.threads),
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
            format!("正在多线程 ZSTD 压缩 ({} 线程)...", strategy.threads),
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
    report(progress, 100, 100, "压缩完成", false);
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
        .ok_or_else(|| msg(format!("无法获取源路径名: {}", source.display())))?;

    if source.is_file() {
        let file = File::create(tar_path).map_err(|e| msg(format!("创建临时 TAR 失败: {}", e)))?;
        let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);
        let mut tar = tar::Builder::new(writer);
        tar.append_path_with_name(source, top)
            .map_err(|e| msg(format!("TAR 添加文件失败: {}", e)))?;
        tar.finish().map_err(|e| msg(format!("TAR 完成失败: {}", e)))?;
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

    let file = File::create(tar_path).map_err(|e| msg(format!("创建临时 TAR 失败: {}", e)))?;
    let writer = std::io::BufWriter::with_capacity(1024 * 1024, file);
    let mut tar = tar::Builder::new(writer);

    for (i, path) in file_paths.iter().enumerate() {
        check_control(cancel, true)?;
        let rel = path
            .strip_prefix(source)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let name = format!("{top}/{rel}");
        tar.append_path_with_name(path, &name)
            .map_err(|e| msg(format!("TAR 添加 {} 失败: {}", path.display(), e)))?;
        let pct = pct_start + (i + 1) * (pct_end - pct_start) / total;
        report(
            progress,
            pct,
            100,
            format!("正在打包 TAR: {}", rel),
            false,
        );
    }

    tar.finish().map_err(|e| msg(format!("TAR 完成失败: {}", e)))?;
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
        let out_file = File::create(output).map_err(|e| msg(format!("创建文件失败: {}", e)))?;
        let hashed = HashingWriter::new(out_file);
        let buf = std::io::BufWriter::with_capacity(1024 * 1024, hashed);
        let mut encoder = zstd::stream::write::Encoder::new(buf, level)
            .map_err(|e| msg(format!("ZSTD 编码器创建失败: {}", e)))?;
        if strategy.threads > 1 {
            encoder
                .multithread(strategy.threads as u32)
                .map_err(|e| msg(format!("ZSTD 多线程配置失败: {}", e)))?;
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
            .map_err(|e| msg(format!("ZSTD 结束失败: {}", e)))?;
        let hashed = buf
            .into_inner()
            .map_err(|e| msg(format!("ZSTD 结束失败: {}", e)))?;
        let (_file, hash) = hashed.finish();
        *slot = Some(hash);
        return Ok(());
    }

    let out_file = File::create(output).map_err(|e| msg(format!("创建文件失败: {}", e)))?;
    let buf = std::io::BufWriter::with_capacity(1024 * 1024, out_file);
    let mut encoder = zstd::stream::write::Encoder::new(buf, level)
        .map_err(|e| msg(format!("ZSTD 编码器创建失败: {}", e)))?;

    if strategy.threads > 1 {
        encoder
            .multithread(strategy.threads as u32)
            .map_err(|e| msg(format!("ZSTD 多线程配置失败: {}", e)))?;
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
        .map_err(|e| msg(format!("ZSTD 结束失败: {}", e)))?;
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
        File::open(input).map_err(|e| msg(format!("无法打开文件: {}", e)))?,
    );
    let mut read_buf = [0u8; 1024 * 1024];
    let mut written = 0u64;

    loop {
        check_control(cancel, false)?;
        let n = input_file
            .read(&mut read_buf)
            .map_err(|e| msg(format!("读取失败: {}", e)))?;
        if n == 0 {
            break;
        }
        encoder
            .write_all(&read_buf[..n])
            .map_err(|e| msg(format!("ZSTD 写入失败: {}", e)))?;
        written += n as u64;
        if total_size > 0 {
            let pct = pct_start + (written as usize * (pct_end - pct_start) / total_size as usize);
            report(progress, pct.min(pct_end), 100, "正在 ZSTD 编码...", false);
        }
    }
    Ok(())
}
