use crate::analysis::format_size;

use crate::cancel::CancelToken;

use crate::error::{msg, Result};

use crate::format::detect_archive_type;

use crate::path::{
    is_path_within_base, next_unique_path, resolve_safe_child_path, sevenz_extract_temp_dir,
    strip_archive_suffix,
};

use crate::progress::{Progress, ProgressReporter};

use crate::strategy::DecompressionStrategy;

use flate2::read::GzDecoder;

use std::fs::{self, File};

use std::io::{copy, BufWriter, Read};

use std::path::{Path, PathBuf};

use std::time::Instant;

use tar::Archive;

use walkdir::WalkDir;

use xz2::read::XzDecoder;

use zip::ZipArchive;



#[derive(Debug, Clone)]

pub struct DecompressRequest {

    pub source: PathBuf,

    pub output: PathBuf,

    pub strategy: DecompressionStrategy,

    pub cancel: Option<CancelToken>,

}



#[derive(Debug, Clone, serde::Serialize)]

pub struct DecompressResult {

    pub output_path: PathBuf,

    pub file_count: usize,

    pub total_size: u64,

    pub duration_secs: f64,

}



impl DecompressResult {

    pub fn summary(&self) -> String {

        format!(

            "解压完成！\n解压位置: {}\n文件数量: {}\n总大小: {} ({:.2} MB)\n耗时: {:.2}秒",

            self.output_path.display(),

            self.file_count,

            format_size(self.total_size),

            self.total_size as f64 / (1024.0 * 1024.0),

            self.duration_secs

        )

    }

}



struct DecompressStats {

    file_count: usize,

    total_size: u64,

}



impl DecompressStats {

    fn new() -> Self {

        Self {

            file_count: 0,

            total_size: 0,

        }

    }



    fn add_file(&mut self, size: u64) {

        self.file_count += 1;

        self.total_size += size;

    }

}



pub fn decompress(

    request: DecompressRequest,

    progress: &mut dyn ProgressReporter,

) -> Result<DecompressResult> {

    let source = &request.source;

    let output = &request.output;

    let cancel = request.cancel.as_ref();



    if !source.exists() {

        return Err(msg(format!("源文件不存在: {}", source.display())));

    }



    std::fs::create_dir_all(output).map_err(|e| msg(format!("无法创建输出目录: {}", e)))?;

    let output_base = std::fs::canonicalize(output).unwrap_or_else(|_| output.clone());



    let start_time = Instant::now();

    let archive_type =

        detect_archive_type(source).ok_or_else(|| msg("无法识别的压缩格式"))?;



    let mut stats = DecompressStats::new();



    let result = match archive_type.as_str() {

        "7z" => decompress_7z(progress, source, output, &output_base, cancel, &mut stats),

        "zip" => decompress_zip(progress, source, output, &output_base, cancel, &mut stats),

        "tar" | "tar.gz" | "tgz" | "tar.xz" | "txz" | "xz" | "tar.zst" | "tzst" => {

            decompress_tar(

                progress,

                source,

                output,

                &output_base,

                &archive_type,

                cancel,

                &mut stats,

            )

        }

        "gz" => {

            if decompress_tar(

                progress,

                source,

                output,

                &output_base,

                "gz",

                cancel,

                &mut stats,

            )

            .is_err()

            {

                decompress_raw_gzip(progress, source, output, cancel, &mut stats)?;

            }

            Ok(())

        }

        "zst" | "zstd" => decompress_zst(progress, source, output, cancel, &mut stats),

        _ => Err(msg(format!("尚未实现对 {} 格式的支持", archive_type))),

    };



    if let Err(e) = result {

        cleanup_partial_output(output, &archive_type);

        return Err(e);

    }



    if let Some(token) = cancel {

        if token.is_cancelled() {

            cleanup_partial_output(output, &archive_type);

            return Err(msg("操作已取消"));

        }

    }



    let duration = start_time.elapsed();

    report(progress, 100, 100, "完成", false);



    Ok(DecompressResult {

        output_path: output.clone(),

        file_count: stats.file_count,

        total_size: stats.total_size,

        duration_secs: duration.as_secs_f64(),

    })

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



fn report(

    progress: &mut dyn ProgressReporter,

    current: usize,

    total: usize,

    message: impl Into<String>,

    is_indeterminate: bool,

) {

    progress.report(Progress::new(current, total, message, is_indeterminate));

}



fn cleanup_partial_output(output: &Path, archive_type: &str) {

    if matches!(archive_type, "gz" | "zst" | "zstd") {

        if output.is_file() {

            let _ = fs::remove_file(output);

        } else if output.is_dir() {

            if let Ok(entries) = fs::read_dir(output) {

                for entry in entries.flatten() {

                    let path = entry.path();

                    if path.is_file()

                        && path.metadata().map(|m| m.len()).unwrap_or(1) == 0

                    {

                        let _ = fs::remove_file(path);

                    }

                }

            }

            if fs::read_dir(output)

                .map(|mut d| d.next().is_none())

                .unwrap_or(false)

            {

                let _ = fs::remove_dir(output);

            }

        }

    } else if output.exists() {

        let _ = fs::remove_dir_all(output);

    }

}



fn decompress_7z(

    progress: &mut dyn ProgressReporter,

    source: &Path,

    output: &Path,

    output_base: &Path,

    cancel: Option<&CancelToken>,

    stats: &mut DecompressStats,

) -> Result<()> {

    report(progress, 10, 100, "正在准备 7z 解压...", true);

    check_control(cancel, true)?;



    let temp_dir = sevenz_extract_temp_dir(output)?;

    let temp_dir = fs::canonicalize(&temp_dir).unwrap_or(temp_dir);



    let fallback_name = source

        .file_name()

        .and_then(|n| n.to_str())

        .map(strip_archive_suffix)

        .filter(|s| !s.is_empty());



    let extract_result = (|| {

        sevenz_rust::decompress_file_with_extract_fn(source, &temp_dir, |entry, reader, _| {

            extract_sevenz_entry(entry, reader, &temp_dir, fallback_name.as_deref())

        })

        .map_err(|e| msg(format!("7z 解压失败: {}", e)))?;

        let temp_canon = fs::canonicalize(&temp_dir).unwrap_or_else(|_| temp_dir.clone());

        validate_tree_within_base(&temp_dir, &temp_canon)?;

        move_dir_contents(&temp_dir, output)?;

        validate_tree_and_accumulate_stats(output, output_base, stats)?;

        Ok(())

    })();



    let _ = fs::remove_dir_all(&temp_dir);



    extract_result

}



/// 安全提取单个 7z 条目。跳过空名根目录占位项（Windows 上 `dest.join("")` 会生成非法路径）。
fn extract_sevenz_entry(

    entry: &sevenz_rust::SevenZArchiveEntry,

    reader: &mut dyn Read,

    dest_base: &Path,

    fallback_name: Option<&str>,

) -> std::result::Result<bool, sevenz_rust::Error> {

    use sevenz_rust::Error as SzError;



    if entry.is_anti_item() {

        return Ok(true);

    }



    let name = entry.name().trim();

    if name.is_empty() || name == "." {

        if entry.size() > 0 && entry.has_stream() && !entry.is_directory() {

            let file_name = fallback_name.unwrap_or("content");

            let dest_path = dest_base.join(file_name);

            if let Some(parent) = dest_path.parent() {

                fs::create_dir_all(parent).map_err(SzError::io)?;

            }

            let file = File::create(&dest_path).map_err(|e| {

                SzError::io_msg(e, dest_path.to_string_lossy().to_string())

            })?;

            let mut writer = BufWriter::new(file);

            copy(reader, &mut writer).map_err(SzError::io)?;

        }

        return Ok(true);

    }



    let relative = normalize_sevenz_entry_name(name);

    let dest_path = resolve_safe_child_path(dest_base, &relative)

        .map_err(|e| SzError::other(e.to_string()))?;



    if entry.is_directory() {

        if !dest_path.exists() {

            fs::create_dir_all(&dest_path).map_err(SzError::io)?;

        }

    } else {

        if let Some(parent) = dest_path.parent() {

            fs::create_dir_all(parent).map_err(SzError::io)?;

        }

        let file = File::create(&dest_path).map_err(|e| {

            SzError::io_msg(e, dest_path.to_string_lossy().to_string())

        })?;

        if entry.size() > 0 {

            let mut writer = BufWriter::new(file);

            copy(reader, &mut writer).map_err(SzError::io)?;

        }

    }

    Ok(true)

}



/// 将 7z 条目名规范化为相对路径（去除前导 `./`、`/`、`\`）。
fn normalize_sevenz_entry_name(name: &str) -> PathBuf {

    let mut rest = name.trim();

    while rest.starts_with("./") {

        rest = &rest[2..];

    }

    while rest.starts_with('/') || rest.starts_with('\\') {

        rest = &rest[1..];

    }

    PathBuf::from(rest)

}



fn move_dir_contents(from: &Path, to: &Path) -> Result<()> {

    fs::create_dir_all(to).map_err(|e| msg(format!("无法创建输出目录: {}", e)))?;

    for entry in fs::read_dir(from).map_err(|e| msg(format!("读取临时目录失败: {}", e)))? {

        let entry = entry.map_err(|e| msg(format!("读取条目失败: {}", e)))?;

        let dest = to.join(entry.file_name());

        move_path(&entry.path(), &dest)

            .map_err(|e| msg(format!("移动文件失败: {}", e)))?;

    }

    Ok(())

}



fn is_cross_device_error(err: &std::io::Error) -> bool {

    if err.kind() == std::io::ErrorKind::CrossesDevices {

        return true;

    }

    #[cfg(windows)]

    if err.raw_os_error() == Some(17) {

        return true;

    }

    #[cfg(unix)]

    if err.raw_os_error() == Some(18) {

        return true;

    }

    false

}



/// 同盘 `rename`；跨盘时复制后删除源（Windows error 17 / Unix EXDEV）。
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {

    match fs::rename(from, to) {

        Ok(()) => Ok(()),

        Err(err) if is_cross_device_error(&err) => {

            if from.is_dir() {

                copy_dir_all(from, to)?;

                fs::remove_dir_all(from)

            } else {

                if let Some(parent) = to.parent() {

                    fs::create_dir_all(parent)?;

                }

                fs::copy(from, to)?;

                fs::remove_file(from)

            }

        }

        Err(err) => Err(err),

    }

}



fn copy_dir_all(from: &Path, to: &Path) -> std::io::Result<()> {

    fs::create_dir_all(to)?;

    for entry in fs::read_dir(from)? {

        let entry = entry?;

        let dest = to.join(entry.file_name());

        if entry.file_type()?.is_dir() {

            copy_dir_all(&entry.path(), &dest)?;

        } else {

            fs::copy(entry.path(), dest)?;

        }

    }

    Ok(())

}



fn validate_tree_and_accumulate_stats(

    root: &Path,

    base: &Path,

    stats: &mut DecompressStats,

) -> Result<()> {

    for entry in WalkDir::new(root)

        .follow_links(false)

        .into_iter()

        .filter_map(|e| e.ok())

    {

        let entry_path = entry.path();

        if !is_path_within_base(entry_path, base) {

            return Err(msg(format!(

                "解压产物越界: {} (基准: {})",

                entry_path.display(),

                base.display()

            )));

        }

        if entry_path.is_file() {

            let len = entry_path

                .metadata()

                .ok()

                .map(|m| m.len())

                .unwrap_or(0);

            stats.add_file(len);

        }

    }

    Ok(())

}



fn validate_tree_within_base(root: &Path, base: &Path) -> Result<()> {

    for entry in WalkDir::new(root)

        .follow_links(false)

        .into_iter()

        .filter_map(|e| e.ok())

    {

        let entry_path = entry.path();

        if !is_path_within_base(entry_path, base) {

            return Err(msg(format!(

                "解压产物越界: {} (基准: {})",

                entry_path.display(),

                base.display()

            )));

        }

    }

    Ok(())

}



fn decompress_zip(

    progress: &mut dyn ProgressReporter,

    source: &Path,

    output: &Path,

    output_base: &Path,

    cancel: Option<&CancelToken>,

    stats: &mut DecompressStats,

) -> Result<()> {

    let file = File::open(source).map_err(|e| msg(format!("无法打开文件: {}", e)))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

    let mut archive =

        ZipArchive::new(reader).map_err(|e| msg(format!("无效的 ZIP 文件: {}", e)))?;

    let total = archive.len();

    // Zip bomb protection: cap output at 100x source size (min 10 GB)
    let source_size = std::fs::metadata(source)
        .map(|m| m.len())
        .unwrap_or(0);
    let max_output = (source_size as u128).saturating_mul(100).max(10 * 1024 * 1024 * 1024);
    let mut total_written: u128 = 0;



    for i in 0..total {

        check_control(cancel, true)?;



        let mut file = archive

            .by_index(i)

            .map_err(|e| msg(format!("ZIP 读取错误: {}", e)))?;

        let relative = match file.enclosed_name() {

            Some(path) => path.to_path_buf(),

            None => continue,

        };

        let outpath = resolve_safe_child_path(output, &relative)?;



        if !is_path_within_base(&outpath, output_base) {

            return Err(msg(format!(

                "拒绝越界路径: {} (基准: {})",

                outpath.display(),

                output_base.display()

            )));

        }



        let name = file.name().to_string();

        let name_display = if name.is_empty() || name.contains('\u{FFFD}') {

            let raw = file.name_raw();

            let gbk = encoding_rs::Encoding::for_label(b"gbk").unwrap_or(encoding_rs::UTF_8);

            let (decoded, _, had_errors) = gbk.decode(raw);

            if had_errors {

                String::from_utf8_lossy(raw).to_string()

            } else {

                decoded.into_owned()

            }

        } else {

            name.clone()

        };

        let short_name = Path::new(&name_display)

            .file_name()

            .map(|s| s.to_string_lossy().into_owned())

            .unwrap_or(name_display);



        report(

            progress,

            i + 1,

            total,

            format!("正在提取 (ZIP): {}", short_name),

            false,

        );



        if (*file.name()).ends_with('/') {

            fs::create_dir_all(&outpath).ok();

        } else {

            if let Some(p) = outpath.parent() {

                if !p.exists() {

                    fs::create_dir_all(p).ok();

                }

            }

            let outfile =

                File::create(&outpath).map_err(|e| msg(format!("无法创建文件: {}", e)))?;

            let mut writer = std::io::BufWriter::with_capacity(512 * 1024, outfile);

            let copied = copy(&mut file, &mut writer)

                .map_err(|e| msg(format!("写入文件失败: {}", e)))?;

            total_written = total_written.saturating_add(copied as u128);
            if total_written > max_output {
                return Err(msg(format!("压缩炸弹防护: 解压后大小超过 {} GB", max_output / (1024*1024*1024))));
            }
            stats.add_file(copied);

        }

    }

    Ok(())

}






fn decompress_tar(

    progress: &mut dyn ProgressReporter,

    source: &Path,

    output: &Path,

    output_base: &Path,

    archive_type: &str,

    cancel: Option<&CancelToken>,

    stats: &mut DecompressStats,

) -> Result<()> {

    let file = File::open(source).map_err(|e| msg(format!("无法打开文件: {}", e)))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);



    let mut archive = match archive_type {

        "tar.gz" | "tgz" | "gz" => {

            Archive::new(Box::new(GzDecoder::new(reader)) as Box<dyn Read>)

        }

        "tar.xz" | "txz" | "xz" => {

            Archive::new(Box::new(XzDecoder::new(reader)) as Box<dyn Read>)

        }

        "tar.zst" | "tzst" => Archive::new(Box::new(

            zstd::stream::read::Decoder::new(reader)

                .map_err(|e| msg(format!("ZSTD 解码器创建失败: {}", e)))?,

        )

            as Box<dyn Read>),

        _ => Archive::new(Box::new(reader) as Box<dyn Read>),

    };



    report(progress, 5, 100, "正在解压 TAR...", false);



    let entries: Vec<_> = archive

        .entries()

        .map_err(|e| msg(format!("无法读取 TAR 索引: {}", e)))?

        .collect::<std::result::Result<Vec<_>, _>>()

        .map_err(|e| msg(format!("TAR 条目错误: {}", e)))?;



    let entry_count = entries.len();

    let total = entry_count.max(1);



    for (idx, mut entry) in entries.into_iter().enumerate() {

        check_control(cancel, true)?;



        let path = entry

            .path()

            .map_err(|e| msg(format!("路径错误: {}", e)))?

            .to_path_buf();

        let outpath = resolve_safe_child_path(output, &path)?;



        if !is_path_within_base(&outpath, output_base) {

            return Err(msg(format!(

                "拒绝越界路径: {} (基准: {})",

                outpath.display(),

                output_base.display()

            )));

        }



        let name = outpath

            .file_name()

            .and_then(|n| n.to_str())

            .unwrap_or("");

        let pct = 5 + ((idx + 1) * 95 / total);

        report(progress, pct, 100, format!("正在提取: {}", name), false);



        let header = entry.header().clone();

        entry

            .unpack(&outpath)

            .map_err(|e| msg(format!("提取失败: {}", e)))?;



        if header.entry_type().is_file() {

            let len = header.size().unwrap_or(0);

            stats.add_file(len);

        }

    }



    if entry_count == 0 {

        report(progress, 100, 100, "TAR 为空，解压完成", false);

    }



    Ok(())

}



fn decompress_raw_gzip(

    progress: &mut dyn ProgressReporter,

    source: &Path,

    output: &Path,

    cancel: Option<&CancelToken>,

    stats: &mut DecompressStats,

) -> Result<()> {

    check_control(cancel, true)?;



    let file = File::open(source).map_err(|e| msg(format!("无法打开文件: {}", e)))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

    let mut decoder = GzDecoder::new(reader);



    let input_name = source

        .file_name()

        .and_then(|n| n.to_str())

        .unwrap_or("output");

    let out_name = strip_archive_suffix(input_name);

    let out_file_path = next_unique_path(&output.join(&out_name));

    let out_file = File::create(&out_file_path)

        .map_err(|e| msg(format!("无法创建文件: {}", e)))?;

    let mut writer = std::io::BufWriter::with_capacity(1024 * 1024, out_file);



    report(

        progress,

        20,

        100,

        format!("正在解压 GZIP: {}", out_name),

        false,

    );

    let copied = match copy(&mut decoder, &mut writer) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&out_file_path);
            return Err(msg(format!("GZIP 解压失败: {}", e)));
        }
    };

    stats.add_file(copied);
    report(progress, 100, 100, "GZIP 解压完成", false);
    Ok(())
}


fn decompress_zst(
    progress: &mut dyn ProgressReporter,

    source: &Path,

    output: &Path,

    cancel: Option<&CancelToken>,

    stats: &mut DecompressStats,

) -> Result<()> {

    check_control(cancel, true)?;



    let file = File::open(source).map_err(|e| msg(format!("无法打开文件: {}", e)))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

    let mut decoder = zstd::stream::read::Decoder::new(reader)

        .map_err(|e| msg(format!("ZSTD 解码器创建失败: {}", e)))?;



    let input_name = source

        .file_name()

        .and_then(|n| n.to_str())

        .unwrap_or("output");

    let out_name = strip_archive_suffix(input_name);

    let out_file_path = next_unique_path(&output.join(&out_name));

    let out_file = File::create(&out_file_path)

        .map_err(|e| msg(format!("无法创建文件: {}", e)))?;

    let mut writer = std::io::BufWriter::with_capacity(1024 * 1024, out_file);



    report(

        progress,

        20,

        100,

        format!("正在解压 ZSTD: {}", out_name),

        false,

    );

    let copied = match copy(&mut decoder, &mut writer) {
        Ok(n) => {
            drop(writer);
            n
        }
        Err(e) => {
            drop(writer);
            let _ = fs::remove_file(&out_file_path);
            return Err(msg(format!("ZSTD 解压失败: {}", e)));
        }
    };

    stats.add_file(copied);



    report(

        progress,

        100,

        100,

        format!("ZSTD 解压完成: {} ({} 字节)", out_name, copied),

        false,

    );

    Ok(())

}



#[cfg(test)]

mod tests {

    use super::*;

    use crate::progress::NoopProgress;

    use sevenz_rust::SevenZWriter;



    #[test]

    fn normalize_sevenz_entry_name_strips_leading_slashes() {

        assert_eq!(

            normalize_sevenz_entry_name("./foo/bar"),

            PathBuf::from("foo/bar")

        );

        assert_eq!(

            normalize_sevenz_entry_name("/foo/bar"),

            PathBuf::from("foo/bar")

        );

    }



    #[test]

    fn decompress_7z_roundtrip_single_file() {

        let dir = std::env::temp_dir().join(format!(

            "bc7z_test_{}",

            std::process::id(),

        ));

        let _ = fs::remove_dir_all(&dir);

        fs::create_dir_all(&dir).unwrap();

        let src = dir.join("hello.txt");

        fs::write(&src, b"hello 7z").unwrap();

        let archive = dir.join("test.7z");

        let output = dir.join("out");

        let mut writer = SevenZWriter::create(&archive).unwrap();

        writer.push_source_path(&src, |_| true).unwrap();

        writer.finish().unwrap();



        decompress(

            DecompressRequest {

                source: archive,

                output: output.clone(),

                strategy: DecompressionStrategy {

                    threads: 1,

                    description: "test".into(),

                },

                cancel: None,

            },

            &mut NoopProgress,

        )

        .unwrap();



        assert_eq!(fs::read_to_string(output.join("test")).unwrap(), "hello 7z");

        let _ = fs::remove_dir_all(&dir);

    }

}
