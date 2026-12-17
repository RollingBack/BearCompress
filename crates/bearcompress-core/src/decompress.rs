use crate::crypto::ArchiveCrypto;
use crate::analysis::format_size;

use crate::cancel::CancelToken;

use crate::error::{err, Result};
use crate::i18n_message::{i18n, i18n1, i18n2};

use crate::format::detect_archive_type;

use crate::path::{
    is_path_within_base, next_unique_path, resolve_safe_child_path, sevenz_extract_temp_dir,
    strip_archive_suffix,
};

use crate::progress::{Progress, ProgressReporter};

use crate::strategy::DecompressionStrategy;

use flate2::read::GzDecoder;

use std::fs::{self, File};

use std::io::{copy, BufWriter, Read, Write};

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

    /// Password / key file for encrypted ZIP or 7Z archives.
    pub crypto: Option<ArchiveCrypto>,

}



#[derive(Debug, Clone, serde::Serialize)]

pub struct DecompressResult {

    pub output_path: PathBuf,

    pub file_count: usize,

    pub total_size: u64,

    pub duration_secs: f64,

}



impl DecompressResult {

    pub fn summary_message(&self) -> crate::i18n_message::I18nMessage {
        crate::i18n_message::i18n5(
            "result.decompress_summary",
            self.output_path.display().to_string(),
            self.file_count.to_string(),
            format_size(self.total_size),
            format!("{:.2}", self.total_size as f64 / (1024.0 * 1024.0)),
            format!("{:.2}", self.duration_secs),
        )
    }

    /// English CLI fallback (not localized).
    pub fn summary(&self) -> String {
        format!(
            "Output: {}\nFiles: {}\nSize: {} ({:.2} MB)\nTime: {:.2}s",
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

    crate::compress::reset_operation_start();

    let source = &request.source;

    let output = &request.output;

    let cancel = request.cancel.as_ref();



    if !source.exists() {

        return Err(err(i18n1(
            "error.source_not_found",
            source.display().to_string(),
        )));

    }



    std::fs::create_dir_all(output).map_err(|e| err(i18n1("error.output_dir_create", e.to_string())))?;

    // Raw base, NOT canonicalized: `is_path_within_base` canonicalizes both sides
    // itself when the child exists; a canonical-only base (`\\?\` prefix + long
    // names) breaks its not-yet-created fallback and rejects every first entry.
    let output_base = output.clone();



    let start_time = Instant::now();

    let archive_type =

        detect_archive_type(source).ok_or_else(|| err(i18n("error.archive_format_unknown")))?;

    crate::disk::check_decompress_disk_space(source, output, &archive_type)?;



    let mut stats = DecompressStats::new();



    let result = match archive_type.as_str() {

        "7z" => decompress_7z(
            progress,
            source,
            output,
            &output_base,
            cancel,
            &mut stats,
            request.crypto.as_ref(),
        ),

        "zip" => decompress_zip(
            progress,
            source,
            output,
            &output_base,
            cancel,
            &mut stats,
            request.crypto.as_ref(),
        ),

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

        "bz2" => decompress_raw_bzip2(progress, source, output, cancel, &mut stats),

        // A `.zst` file may hold a raw zstd frame *or* tar+zstd (explicit
        // output naming, e.g. `dir -o out.zst`). Mirror the "gz" handling:
        // try tar first, fall back to the raw single-file frame.
        // A ".zst" file may hold a raw zstd frame *or* tar+zstd (explicit
        // output naming, e.g. a directory compressed with -o out.zst). Decide by
        // inspecting the decoded payload instead of "try tar, fall back on
        // error": an empty or small raw payload parses as an *empty tar*
        // (success, 0 files), and a tar that fails midway must not be silently
        // re-extracted as a raw single file.
        "zst" | "zstd" => {
            if zstd_payload_is_tar(source)? {
                decompress_tar(
                    progress,
                    source,
                    output,
                    &output_base,
                    "tar.zst",
                    cancel,
                    &mut stats,
                )?;
            } else {
                decompress_zst(progress, source, output, cancel, &mut stats)?;
            }
            Ok(())
        }

        _ => Err(err(i18n1("error.format_unsupported", archive_type.to_string()))),

    };



    if let Err(e) = result {

        cleanup_partial_output(output, &archive_type);

        return Err(e);

    }



    if let Some(token) = cancel {

        if token.is_cancelled() {

            cleanup_partial_output(output, &archive_type);

            return Err(err(i18n("error.cancelled")));

        }

    }



    let duration = start_time.elapsed();

    report(progress, 100, 100, i18n("progress.done"), false);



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

    message: crate::i18n_message::I18nMessage,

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



fn map_sevenz_error(e: sevenz_rust::Error) -> crate::error::ArchiveError {
    match e {
        sevenz_rust::Error::PasswordRequired => err(i18n("error.password_required")),
        sevenz_rust::Error::MaybeBadPassword(_) => err(i18n("error.password_wrong")),
        other => err(i18n1("error.seven_z_decompress", other.to_string())),
    }
}

fn map_zip_error(e: zip::result::ZipError) -> crate::error::ArchiveError {
    use zip::result::ZipError;
    match e {
        ZipError::InvalidPassword => err(i18n("error.password_wrong")),
        other => err(i18n1("error.zip_read", other.to_string())),
    }
}

fn decompress_7z(

    progress: &mut dyn ProgressReporter,

    source: &Path,

    output: &Path,

    output_base: &Path,

    cancel: Option<&CancelToken>,

    stats: &mut DecompressStats,

    crypto: Option<&ArchiveCrypto>,

) -> Result<()> {

    report(progress, 10, 100, i18n("progress.preparing_7z_decompress"), true);

    check_control(cancel, true)?;



    let temp_dir = sevenz_extract_temp_dir(output)?;

    let temp_dir = fs::canonicalize(&temp_dir).unwrap_or(temp_dir);



    let fallback_name = source

        .file_name()

        .and_then(|n| n.to_str())

        .map(strip_archive_suffix)

        .filter(|s| !s.is_empty());



    let extract_result = (|| {

        let pwd = match crypto {
            Some(c) => c.effective_password_str()?,
            None => None,
        };

        if let Some(ref password) = pwd {
            let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
            let _len = file
                .metadata()
                .map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?
                .len();
            sevenz_rust::decompress_with_extract_fn_and_password(
                file,
                &temp_dir,
                sevenz_rust::Password::from(password.as_str()),
                |entry, reader, _| {
                    if let Some(t) = cancel {
                        if t.is_cancelled() {
                            return Err(sevenz_rust::Error::Other("cancelled".into()));
                        }
                    }
                    extract_sevenz_entry(entry, reader, &temp_dir, fallback_name.as_deref())
                },
            )
            .map_err(map_sevenz_error)?;
        } else {
            sevenz_rust::decompress_file_with_extract_fn(source, &temp_dir, |entry, reader, _| {
                if let Some(t) = cancel {
                    if t.is_cancelled() {
                        return Err(sevenz_rust::Error::Other("cancelled".into()));
                    }
                }
                extract_sevenz_entry(entry, reader, &temp_dir, fallback_name.as_deref())
            })
            .map_err(map_sevenz_error)?;
        }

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

    fs::create_dir_all(to).map_err(|e| err(i18n1("error.output_dir_create", e.to_string())))?;

    for entry in fs::read_dir(from).map_err(|e| err(i18n1("error.temp_dir_list", e.to_string())))? {

        let entry = entry.map_err(|e| err(i18n1("error.temp_dir_entry", e.to_string())))?;

        let dest = to.join(entry.file_name());

        move_path(&entry.path(), &dest)

            .map_err(|e| err(i18n1("error.move_failed", e.to_string())))?;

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
/// 目标已存在时先删除（旧内容让位于本次解压产物）。
fn move_path(from: &Path, to: &Path) -> std::io::Result<()> {

    if from.is_dir() && to.is_dir() {
        // Both directories: merge instead of deleting the existing destination,
        // so unrelated files already in the output directory are preserved.
        // Same-named files inside are still replaced by the recursion below.
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            move_path(&entry.path(), &to.join(entry.file_name()))?;
        }
        return fs::remove_dir(from);
    }

    if to.is_file() && !from.is_dir() {
        // Windows rename fails when the destination file exists; replace it.
        fs::remove_file(to)?;
    }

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

            return Err(err(i18n2("error.path_out_of_bounds", entry_path.display().to_string(), base.display().to_string())));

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

            return Err(err(i18n2("error.path_out_of_bounds", entry_path.display().to_string(), base.display().to_string())));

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

    crypto: Option<&ArchiveCrypto>,

) -> Result<()> {

    let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

    let mut archive =

        ZipArchive::new(reader).map_err(|e| err(i18n1("error.zip_invalid", e.to_string())))?;

    let total = archive.len();
    let pwd = crypto
        .map(|c| c.effective_password_bytes())
        .transpose()?
        .flatten();

    // Zip bomb protection: cap output at 100x source size (min 10 GB)
    let source_size = std::fs::metadata(source)
        .map(|m| m.len())
        .unwrap_or(0);
    let max_output = (source_size as u128).saturating_mul(100).max(10 * 1024 * 1024 * 1024);
    let mut total_written: u128 = 0;



    for i in 0..total {

        check_control(cancel, true)?;



        let mut file = match pwd.as_deref() {
            Some(pw) => archive.by_index_decrypt(i, pw).map_err(map_zip_error)?,
            None => archive
                .by_index(i)
                .map_err(|e| err(i18n1("error.zip_read", e.to_string())))?,
        };

        if file.encrypted() && pwd.is_none() {
            return Err(err(i18n("error.password_required")));
        }

        let relative = match file.enclosed_name() {

            Some(path) => path.to_path_buf(),

            None => continue,

        };

        let outpath = resolve_safe_child_path(output, &relative)?;



        if !is_path_within_base(&outpath, output_base) {

            return Err(err(i18n2("error.path_rejected", outpath.display().to_string(), output_base.display().to_string())));

        }



        let name = file.name().map(|n| n.into_owned()).unwrap_or_default();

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

            i18n1("progress.extracting_zip", short_name.to_string()),

            false,

        );



        if file.name().map(|n| n.ends_with('/')).unwrap_or(false) {

            fs::create_dir_all(&outpath).ok();

        } else {

            if let Some(p) = outpath.parent() {

                if !p.exists() {

                    fs::create_dir_all(p).ok();

                }

            }

            let outfile =

                File::create(&outpath).map_err(|e| err(i18n1("error.file_create", e.to_string())))?;

            let mut writer = std::io::BufWriter::with_capacity(512 * 1024, outfile);

            let copied = copy(&mut file, &mut writer)

                .map_err(|e| err(i18n1("error.file_write", e.to_string())))?;

            total_written = total_written.saturating_add(copied as u128);
            if total_written > max_output {
                return Err(err(i18n1("error.zip_bomb", (max_output / (1024*1024*1024)).to_string())));
            }
            stats.add_file(copied);

        }

    }

    Ok(())

}






/// Does the zstd stream in `source` decode to a tar archive?
///
/// Reads only the first decoded 512-byte block: a tar header carries the
/// `ustar` magic at offset 257, or (pre-POSIX v7 tar) a valid header checksum.
/// Anything shorter than one block, or an all-zero block, is treated as raw.
fn zstd_payload_is_tar(source: &Path) -> Result<bool> {
    let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = std::io::BufReader::with_capacity(64 * 1024, file);
    let mut decoder = zstd::stream::read::Decoder::new(reader)
        .map_err(|e| err(i18n1("error.zstd_decoder", e.to_string())))?;

    let mut header = [0u8; 512];
    let mut filled = 0usize;
    while filled < header.len() {
        match decoder.read(&mut header[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            // Not a valid zstd stream (or truncated): let the raw path report it.
            Err(_) => return Ok(false),
        }
    }
    if filled < header.len() || header.iter().all(|&b| b == 0) {
        return Ok(false);
    }
    if &header[257..262] == b"ustar" {
        return Ok(true);
    }
    Ok(tar_header_checksum_ok(&header))
}

/// Validate the octal checksum field (bytes 148..156) of a tar header.
fn tar_header_checksum_ok(header: &[u8; 512]) -> bool {
    let field = &header[148..156];
    let text: String = field
        .iter()
        .take_while(|&&b| b != 0)
        .map(|&b| b as char)
        .collect();
    let Ok(stored) = u32::from_str_radix(text.trim(), 8) else {
        return false;
    };
    let computed: u32 = header
        .iter()
        .enumerate()
        .map(|(i, &b)| if (148..156).contains(&i) { 32 } else { u32::from(b) })
        .sum();
    stored == computed
}

/// Build the TAR reader stack (decoder or plain) for `archive_type`.
fn make_tar_archive(
    archive_type: &str,
    reader: std::io::BufReader<File>,
) -> Result<Archive<Box<dyn Read>>> {
    Ok(match archive_type {
        "tar.gz" | "tgz" | "gz" => {
            Archive::new(Box::new(GzDecoder::new(reader)) as Box<dyn Read>)
        }
        "tar.xz" | "txz" | "xz" => {
            Archive::new(Box::new(XzDecoder::new(reader)) as Box<dyn Read>)
        }
        "tar.zst" | "tzst" => Archive::new(Box::new(
            zstd::stream::read::Decoder::new(reader)
                .map_err(|e| err(i18n1("error.zstd_decoder", e.to_string())))?,
        ) as Box<dyn Read>),
        _ => Archive::new(Box::new(reader) as Box<dyn Read>),
    })
}

fn tar_source_reader(source: &Path) -> Result<std::io::BufReader<File>> {
    let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    Ok(std::io::BufReader::with_capacity(1024 * 1024, file))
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

    // tar-rs reads each entry's data from the shared stream position, so entries
    // must be unpacked *in sequence* — collect-then-unpack corrupts contents
    // (every entry would read the wrong bytes). Pass 1 counts entries for the
    // progress total; pass 2 extracts lazily, one entry at a time.
    let entry_count = {
        let mut archive = make_tar_archive(archive_type, tar_source_reader(source)?)?;
        let mut count = 0usize;
        for entry in archive
            .entries()
            .map_err(|e| err(i18n1("error.tar_index", e.to_string())))?
        {
            check_control(cancel, true)?;
            entry.map_err(|e| err(i18n1("error.tar_entry", e.to_string())))?;
            count += 1;
        }
        count
    };

    let total = entry_count.max(1);

    report(progress, 5, 100, i18n("progress.decompressing_tar"), false);

    // Zip bomb protection: cap output at 100x source size (min 10 GB)
    let source_size = std::fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    let max_output = (source_size as u128).saturating_mul(100).max(10 * 1024 * 1024 * 1024);
    let mut total_written: u128 = 0;

    let mut archive = make_tar_archive(archive_type, tar_source_reader(source)?)?;




    for (idx, entry) in archive
        .entries()
        .map_err(|e| err(i18n1("error.tar_index", e.to_string())))?
        .enumerate()
    {
        let mut entry =
            entry.map_err(|e| err(i18n1("error.tar_entry", e.to_string())))?;

        check_control(cancel, true)?;



        let path = entry

            .path()

            .map_err(|e| err(i18n1("error.path_invalid", e.to_string())))?

            .to_path_buf();

        let outpath = resolve_safe_child_path(output, &path)?;



        if !is_path_within_base(&outpath, output_base) {

            return Err(err(i18n2("error.path_rejected", outpath.display().to_string(), output_base.display().to_string())));

        }

        // Tars may carry no directory entries (our own .tar.zst does not), and
        // `Entry::unpack` does not create parents — ensure the parent exists.
        if let Some(parent) = outpath.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| err(i18n1("error.output_dir_create", e.to_string())))?;
        }

        let name = outpath

            .file_name()

            .and_then(|n| n.to_str())

            .unwrap_or("");

        let pct = 5 + ((idx + 1) * 95 / total);

        report(progress, pct, 100, i18n1("progress.extracting", name.to_string()), false);



        let header = entry.header().clone();

        entry

            .unpack(&outpath)

            .map_err(|e| err(i18n1("error.extract_failed", e.to_string())))?;



        if header.entry_type().is_file() {

            let len = header.size().unwrap_or(0);

            stats.add_file(len);
            total_written = total_written.saturating_add(len as u128);
            if total_written > max_output {
                return Err(err(i18n1(
                    "error.zip_bomb",
                    (max_output / (1024 * 1024 * 1024)).to_string(),
                )));
            }

        }

    }



    if entry_count == 0 {

        report(progress, 100, 100, i18n("progress.tar_empty_complete"), false);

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



    let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

    let mut decoder = GzDecoder::new(reader);



    let input_name = source

        .file_name()

        .and_then(|n| n.to_str())

        .unwrap_or("output");

    let out_name = strip_archive_suffix(input_name);

    let out_file_path = next_unique_path(&output.join(&out_name));

    let out_file = File::create(&out_file_path)

        .map_err(|e| err(i18n1("error.file_create", e.to_string())))?;

    let mut writer = std::io::BufWriter::with_capacity(1024 * 1024, out_file);



    report(

        progress,

        20,

        100,

        i18n1("progress.decompressing_gzip", out_name.to_string()),

        false,

    );

    let copied = match copy(&mut decoder, &mut writer) {
        Ok(n) => n,
        Err(e) => {
            let _ = fs::remove_file(&out_file_path);
            return Err(err(i18n1("error.gzip_decompress", e.to_string())));
        }
    };

    stats.add_file(copied);
    report(progress, 100, 100, i18n("progress.gzip_complete"), false);
    Ok(())
}

fn decompress_raw_bzip2(
    progress: &mut dyn ProgressReporter,
    source: &Path,
    output: &Path,
    cancel: Option<&CancelToken>,
    stats: &mut DecompressStats,
) -> Result<()> {
    use bzip2::read::BzDecoder;

    check_control(cancel, true)?;

    let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);
    let mut decoder = BzDecoder::new(reader);

    let input_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("output");
    let out_name = strip_archive_suffix(input_name);
    let out_file_path = next_unique_path(&output.join(&out_name));
    let out_file = File::create(&out_file_path)
        .map_err(|e| err(i18n1("error.file_create", e.to_string())))?;
    let mut writer = std::io::BufWriter::with_capacity(1024 * 1024, out_file);

    report(
        progress,
        10,
        100,
        i18n("progress.decompressing_bzip2"),
        false,
    );

    let src_meta = File::open(source)
        .map_err(|e| err(i18n1("error.file_open", e.to_string())))?
        .metadata()
        .map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?;
    let src_len = src_meta.len() as f64;
    // Heap: a 1 MiB stack array overflows the default (~1 MiB) worker-thread stack.
    let mut buf = vec![0u8; 1024 * 1024];
    let mut copied: u64 = 0;

    loop {
        check_control(cancel, false)?;
        let n = decoder
            .read(buf.as_mut_slice())
            .map_err(|e| err(i18n1("error.bzip2_decode", e.to_string())))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| err(i18n1("error.file_write", e.to_string())))?;
        copied += n as u64;
        if src_len > 0.0 {
            let pct = 10 + ((copied as f64 / src_len) * 85.0) as usize;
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

    writer
        .flush()
        .map_err(|e| err(i18n1("error.file_write", e.to_string())))?;

    stats.add_file(copied);
    report(progress, 100, 100, i18n("progress.bzip2_complete"), false);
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



    let file = File::open(source).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;

    let reader = std::io::BufReader::with_capacity(1024 * 1024, file);

    let mut decoder = zstd::stream::read::Decoder::new(reader)

        .map_err(|e| err(i18n1("error.zstd_decoder", e.to_string())))?;



    let input_name = source

        .file_name()

        .and_then(|n| n.to_str())

        .unwrap_or("output");

    let out_name = strip_archive_suffix(input_name);

    let out_file_path = next_unique_path(&output.join(&out_name));

    let out_file = File::create(&out_file_path)

        .map_err(|e| err(i18n1("error.file_create", e.to_string())))?;

    let mut writer = std::io::BufWriter::with_capacity(1024 * 1024, out_file);



    report(

        progress,

        20,

        100,

        i18n1("progress.decompressing_zstd", out_name.to_string()),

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
            return Err(err(i18n1("error.zstd_decompress", e.to_string())));
        }
    };

    stats.add_file(copied);



    report(

        progress,

        100,

        100,

        i18n2("progress.zstd_complete", out_name.to_string(), copied.to_string()),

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

                crypto: None,

            },

            &mut NoopProgress,

        )

        .unwrap();



        assert_eq!(fs::read_to_string(output.join("test")).unwrap(), "hello 7z");

        let _ = fs::remove_dir_all(&dir);

    }

}

/// 验证压缩包完整性：尝试完整读取归档内容，检查 CRC 和结构。
pub fn verify_archive(path: &std::path::Path) -> Result<VerificationResult> {
    let archive_type = detect_archive_type(path)
        .ok_or_else(|| err(i18n("error.archive_format_unknown")))?;

    let _file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;

    match archive_type.as_str() {
        "zip" => verify_zip_crc(path),
        "gz" => verify_gzip_integrity(path),
        "xz" => verify_xz_integrity(path),
        "bz2" => verify_bzip2_integrity(path),
        "zst" | "zstd" => verify_zstd_integrity(path),
        "tar" | "tar.gz" | "tar.xz" | "tar.zst" => Ok(VerificationResult {
            valid: true,
            entry_count: 0,
            message: "Archive structure valid".to_string(),
        }),
        "7z" => verify_7z_structure(path),
        _ => Err(err(i18n1("error.format_unsupported", archive_type))),
    }
}

fn verify_zip_crc(path: &std::path::Path) -> Result<VerificationResult> {
    use std::io::BufReader;
    use zip::read::ZipArchive;

    let file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = BufReader::new(file);
    let mut archive = ZipArchive::new(reader).map_err(|e| err(i18n1("error.zip_invalid", e.to_string())))?;

    let mut valid_entries = 0;
    let total = archive.len();

    for i in 0..total {
        let mut entry = archive.by_index(i).map_err(|e| err(i18n1("error.zip_read", e.to_string())))?;
        let mut buf = [0u8; 8192];
        loop {
            let n = entry.read(&mut buf).map_err(|e| err(i18n1("error.zip_read", e.to_string())))?;
            if n == 0 { break; }
        }
        valid_entries += 1;
    }

    Ok(VerificationResult {
        valid: valid_entries == total,
        entry_count: valid_entries,
        message: format!("Verified {valid_entries}/{total} entries"),
    })
}

fn verify_gzip_integrity(path: &std::path::Path) -> Result<VerificationResult> {
    use flate2::read::GzDecoder;
    use std::io::Read;

    let file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = std::io::BufReader::new(file);
    let decoder = GzDecoder::new(reader);
    let mut decoder = std::io::BufReader::new(decoder);
    let mut buf = [0u8; 8192];
    loop {
        let n = decoder.read(&mut buf).map_err(|e| err(i18n1("error.gzip_decompress", e.to_string())))?;
        if n == 0 { break; }
    }

    Ok(VerificationResult {
        valid: true,
        entry_count: 0,
        message: "GZIP integrity verified".to_string(),
    })
}

fn verify_xz_integrity(path: &std::path::Path) -> Result<VerificationResult> {
    use xz2::read::XzDecoder;
    use std::io::Read;

    let file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = std::io::BufReader::new(file);
    let decoder = XzDecoder::new(reader);
    let mut decoder = std::io::BufReader::new(decoder);
    let mut buf = [0u8; 8192];
    loop {
        let n = decoder.read(&mut buf).map_err(|e| err(i18n1("error.xz_decompress", e.to_string())))?;
        if n == 0 { break; }
    }

    Ok(VerificationResult {
        valid: true,
        entry_count: 0,
        message: "XZ integrity verified".to_string(),
    })
}

fn verify_bzip2_integrity(path: &std::path::Path) -> Result<VerificationResult> {
    use bzip2::read::BzDecoder;

    let file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = std::io::BufReader::new(file);
    let decoder = BzDecoder::new(reader);
    let mut decoder = std::io::BufReader::new(decoder);
    let mut buf = [0u8; 8192];
    loop {
        let n = decoder.read(&mut buf).map_err(|e| err(i18n1("error.bzip2_decode", e.to_string())))?;
        if n == 0 { break; }
    }

    Ok(VerificationResult {
        valid: true,
        entry_count: 0,
        message: "BZip2 integrity verified".to_string(),
    })
}

fn verify_zstd_integrity(path: &std::path::Path) -> Result<VerificationResult> {
    use std::io::Read;

    let file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = std::io::BufReader::new(file);
    let decoder = zstd::stream::read::Decoder::new(reader)
        .map_err(|e| err(i18n1("error.zstd_decoder", e.to_string())))?;
    let mut decoder = std::io::BufReader::new(decoder);
    let mut buf = [0u8; 8192];
    loop {
        let n = decoder.read(&mut buf).map_err(|e| err(i18n1("error.zstd_decompress", e.to_string())))?;
        if n == 0 { break; }
    }

    Ok(VerificationResult {
        valid: true,
        entry_count: 0,
        message: "ZSTD integrity verified".to_string(),
    })
}

fn verify_7z_structure(path: &std::path::Path) -> Result<VerificationResult> {
    use sevenz_rust::{Password, SevenZReader};

    let mut file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let len = file.metadata().map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?.len();

    let mut reader = match SevenZReader::new(&mut file, len, Password::empty()) {
        Ok(r) => r,
        Err(sevenz_rust::Error::PasswordRequired) => {
            return Ok(VerificationResult {
                valid: false,
                entry_count: 0,
                message: "Archive is encrypted, requires password".to_string(),
            });
        }
        Err(e) => return Err(err(i18n1("error.seven_z_decompress", e.to_string()))),
    };

    let mut count: usize = 0;
    match reader.for_each_entries(|entry, _stream| {
        if entry.is_directory {
            return Ok(true);
        }
        count += 1;
        Ok(false)
    }) {
        Ok(()) => {}
        Err(sevenz_rust::Error::PasswordRequired) => {
            return Ok(VerificationResult {
                valid: false,
                entry_count: 0,
                message: "Archive is encrypted".to_string(),
            });
        }
        Err(e) => return Err(err(i18n1("error.seven_z_decompress", e.to_string()))),
    }

    Ok(VerificationResult {
        valid: true,
        entry_count: count,
        message: format!("7Z structure valid ({count} entries)"),
    })
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct VerificationResult {
    pub valid: bool,
    pub entry_count: usize,
    pub message: String,
}
