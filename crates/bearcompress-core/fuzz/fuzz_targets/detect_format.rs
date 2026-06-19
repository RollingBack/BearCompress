#![no_main]

use libfuzzer_sys::fuzz_target;

/// Replicate the logic from format.rs detect_archive_type / ArchiveFormat::from_str
fn detect_from_name(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if lower.ends_with(".7z") {
        Some("7z")
    } else if lower.ends_with(".zip") {
        Some("zip")
    } else if lower.ends_with(".tar.zst") || lower.ends_with(".tzst") {
        Some("tar.zst")
    } else if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        Some("tar.gz")
    } else if lower.ends_with(".tar.xz") || lower.ends_with(".txz") {
        Some("tar.xz")
    } else if lower.ends_with(".tar") {
        Some("tar")
    } else if lower.ends_with(".zst") || lower.ends_with(".zstd") {
        Some("zst")
    } else if lower.ends_with(".gz") {
        Some("gz")
    } else if lower.ends_with(".xz") {
        Some("xz")
    } else {
        None
    }
}

/// Replicate ArchiveFormat::from_str
fn from_str(s: &str) -> Option<&'static str> {
    match s.to_lowercase().as_str() {
        "zst" | "zstd" | "tar.zst" => Some("Zstd"),
        "zip" => Some("Zip"),
        "7z" => Some("SevenZ"),
        "tar" => Some("Tar"),
        "tar.gz" | "tgz" | "gz" => Some("TarGz"),
        "tar.xz" | "txz" | "xz" => Some("TarXz"),
        _ => None,
    }
}

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);

    // ── detect_from_name (detect_archive_type) should never panic ──
    let _ = detect_from_name(&s);

    // ── from_str should never panic ──
    let _ = from_str(&s);

    // ── Edge case: file names that match multiple suffixes ──
    // e.g. "archive.tar.gz.zip" should consistently match .zip (last suffix)
    // or "archive.tar.zst.xz" should match .xz
    // The actual behavior depends on suffix matching order — we just want no panic

    // ── Empty string ──
    let _ = detect_from_name("");
    let _ = from_str("");

    // ── Pure dots ──
    let _ = detect_from_name("....");
});
