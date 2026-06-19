//! Pre-flight disk space checks before extraction.

use crate::analysis::format_size;
use crate::error::{err, Result};
use crate::i18n_message::{i18n1, i18n4};
use crate::path::sevenz_extract_volume_candidates;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use tar::Archive;
use zip::ZipArchive;

/// Extra bytes reserved for filesystem metadata, temp probes, and small overhead.
const HEADROOM_BYTES: u64 = 64 * 1024 * 1024;

/// Returns bytes required on disk for extraction (unpacked + archive kept + headroom).
pub fn decompress_required_bytes(source: &Path, archive_type: &str) -> Result<u64> {
    let archive_bytes = std::fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    let unpacked = estimate_unpacked_size(source, archive_type)?;
    Ok(unpacked
        .saturating_add(archive_bytes)
        .saturating_add(HEADROOM_BYTES))
}

/// Fail early when the target volume(s) do not have enough free space.
pub fn check_decompress_disk_space(source: &Path, output: &Path, archive_type: &str) -> Result<()> {
    let required = decompress_required_bytes(source, archive_type)?;
    let unpacked = required
        .saturating_sub(
            std::fs::metadata(source)
                .map(|m| m.len())
                .unwrap_or(0),
        )
        .saturating_sub(HEADROOM_BYTES);

    check_volumes_have_space(required, unpacked, volume_paths_for_decompress(output, archive_type))
}

/// Peak disk for compression: source kept on disk + temp/output peak + headroom.
pub fn compress_required_bytes(
    analysis: &crate::analysis::FileAnalysis,
    format: crate::format::ArchiveFormat,
) -> u64 {
    let source = analysis.total_size.max(1);
    let multiplier = match (format, analysis.is_single_file) {
        (crate::format::ArchiveFormat::Zstd, false) => 3,
        _ => 2,
    };
    source.saturating_mul(multiplier).saturating_add(HEADROOM_BYTES)
}

/// Fail early when the output volume cannot fit the compression working set.
pub fn check_compress_disk_space(
    analysis: &crate::analysis::FileAnalysis,
    output: &Path,
    format: crate::format::ArchiveFormat,
) -> Result<()> {
    let required = compress_required_bytes(analysis, format);
    let source_size = analysis.total_size;
    check_volumes_have_space(
        required,
        source_size,
        vec![volume_check_path(output)],
    )
}

fn check_volumes_have_space(
    required: u64,
    payload_label_bytes: u64,
    volumes: Vec<std::path::PathBuf>,
) -> Result<()> {
    for volume in volumes {
        let available = available_bytes_at(&volume)?;
        if available < required {
            return Err(err(i18n4(
                "error.disk_space_insufficient",
                format_size(required),
                format_size(available),
                volume.display().to_string(),
                format_size(payload_label_bytes),
            )));
        }
    }
    Ok(())
}

fn volume_paths_for_decompress(output: &Path, archive_type: &str) -> Vec<std::path::PathBuf> {
    let mut volumes = vec![volume_check_path(output)];
    if archive_type == "7z" {
        for candidate in sevenz_extract_volume_candidates(output) {
            let path = volume_check_path(&candidate);
            if !volumes.iter().any(|v| v == &path) {
                volumes.push(path);
            }
        }
    }
    volumes
}

fn volume_check_path(path: &Path) -> std::path::PathBuf {
    if path.exists() {
        return path.to_path_buf();
    }
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| Path::new(".").to_path_buf())
}

fn available_bytes_at(path: &Path) -> Result<u64> {
    fs2::available_space(path).map_err(|e| err(i18n1("error.io", e.to_string())))
}

fn estimate_unpacked_size(source: &Path, archive_type: &str) -> Result<u64> {
    let archive_bytes = std::fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    let estimate = match archive_type {
        "zip" => estimate_zip(source)?,
        "7z" => estimate_7z(source).unwrap_or_else(|_| conservative_estimate(archive_bytes)),
        "tar" => estimate_tar_file(source)?,
        "tar.gz" | "tgz" => estimate_tar_stream(
            flate2::read::GzDecoder::new(BufReader::new(File::open(source).map_err(io_err)?)),
        )?,
        "tar.xz" | "txz" | "xz" => estimate_tar_stream(
            xz2::read::XzDecoder::new(BufReader::new(File::open(source).map_err(io_err)?)),
        )?,
        "tar.zst" | "tzst" => estimate_tar_stream(
            zstd::stream::read::Decoder::new(BufReader::new(File::open(source).map_err(io_err)?))
                .map_err(|e| err(i18n1("error.zstd_decoder", e.to_string())))?,
        )?,
        "gz" => estimate_gzip(source)?,
        "zst" | "zstd" => estimate_zstd(source)?,
        _ => conservative_estimate(archive_bytes),
    };
    Ok(estimate.max(archive_bytes))
}

fn conservative_estimate(archive_bytes: u64) -> u64 {
    archive_bytes.saturating_mul(10).max(archive_bytes)
}

fn estimate_zip(source: &Path) -> Result<u64> {
    let file = File::open(source).map_err(io_err)?;
    let reader = BufReader::new(file);
    let mut archive = ZipArchive::new(reader).map_err(|e| err(i18n1("error.zip_invalid", e.to_string())))?;
    let mut total = 0u64;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| err(i18n1("error.zip_read", e.to_string())))?;
        if entry.is_dir() {
            continue;
        }
        total = total.saturating_add(entry.size());
    }
    Ok(total)
}

fn estimate_7z(source: &Path) -> Result<u64> {
    use sevenz_rust::{Password, SevenZReader};

    let mut file = File::open(source).map_err(io_err)?;
    let len = file
        .metadata()
        .map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?
        .len();
    let reader = SevenZReader::new(&mut file, len, Password::empty())
        .map_err(|e| err(i18n1("error.seven_z_decompress", e.to_string())))?;
    let total = reader
        .archive()
        .files
        .iter()
        .filter(|entry| !entry.is_directory)
        .map(|entry| entry.size())
        .fold(0u64, u64::saturating_add);
    Ok(total)
}

fn estimate_tar_file(source: &Path) -> Result<u64> {
    estimate_tar_stream(BufReader::new(File::open(source).map_err(io_err)?))
}

fn estimate_tar_stream<R: Read>(reader: R) -> Result<u64> {
    let mut archive = Archive::new(reader);
    let mut total = 0u64;
    for entry in archive
        .entries()
        .map_err(|e| err(i18n1("error.tar_index", e.to_string())))?
    {
        let entry = entry.map_err(|e| err(i18n1("error.tar_entry", e.to_string())))?;
        if entry.header().entry_type().is_file() {
            total = total.saturating_add(entry.header().size().unwrap_or(0));
        }
    }
    Ok(total)
}

fn estimate_gzip(source: &Path) -> Result<u64> {
    let archive_bytes = std::fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    if archive_bytes < 18 {
        return Ok(conservative_estimate(archive_bytes));
    }
    let mut file = File::open(source).map_err(io_err)?;
    file.seek(SeekFrom::End(-4)).map_err(io_err)?;
    let mut tail = [0u8; 4];
    file.read_exact(&mut tail).map_err(io_err)?;
    let isize = u32::from_le_bytes(tail) as u64;
    if isize == 0 {
        Ok(conservative_estimate(archive_bytes))
    } else {
        Ok(isize)
    }
}

fn estimate_zstd(source: &Path) -> Result<u64> {
    use zstd::zstd_safe::get_frame_content_size;

    let bytes = std::fs::read(source).map_err(io_err)?;
    match get_frame_content_size(&bytes) {
        Ok(Some(size)) => Ok(size),
        Ok(None) | Err(_) => Ok(conservative_estimate(bytes.len() as u64)),
    }
}

fn io_err(e: std::io::Error) -> crate::error::ArchiveError {
    err(i18n1("error.io", e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn compress_required_scales_with_source() {
        use crate::analysis::FileAnalysis;
        use crate::format::ArchiveFormat;

        let analysis = FileAnalysis {
            is_single_file: true,
            file_count: 1,
            dir_count: 0,
            total_size: 1000,
            path: "test".to_string(),
        };
        let required = compress_required_bytes(&analysis, ArchiveFormat::Zstd);
        assert_eq!(required, 1000 * 2 + HEADROOM_BYTES);
    }

    #[test]
    fn required_bytes_includes_archive_and_headroom() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("tiny.txt");
        std::fs::write(&path, b"hello").unwrap();
        let required = decompress_required_bytes(&path, "gz").unwrap();
        assert!(required >= 5 + HEADROOM_BYTES);
    }

    #[test]
    fn gzip_isize_estimate() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("data.gz");
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(b"payload").unwrap();
        let compressed = encoder.finish().unwrap();
        std::fs::write(&path, compressed).unwrap();
        assert_eq!(estimate_gzip(&path).unwrap(), 7);
    }
}
