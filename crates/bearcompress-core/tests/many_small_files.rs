//! Regression: the zstd/bzip2 copy loops used to hold a 1 MiB buffer **on the
//! stack**, which overflowed the default (~1 MiB) stack of the worker threads
//! spawned by the GUI/CLI — every zst/bz2 compression crashed the process.
//! These tests run the real workloads on default-stack threads, like the app.

use bearcompress_core::*;
use std::io::Write;
use std::path::{Path, PathBuf};

/// `dirs` subdirectories × `per_dir` tiny text files.
fn make_small_files(root: &Path, dirs: usize, per_dir: usize) {
    for d in 0..dirs {
        let sub = root.join(format!("d{d:02}"));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..per_dir {
            let path = sub.join(format!("f{f:04}.txt"));
            let mut w = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
            writeln!(w, "hello bear {d}-{f}").unwrap();
        }
    }
}

/// Run `compress` on a fresh default-stack thread (the egui/tauri worker shape).
fn compress_on_thread(
    src: PathBuf,
    out: PathBuf,
    format: ArchiveFormat,
) -> CompressResult {
    std::thread::spawn(move || {
        let analysis = analyze_path(&src).unwrap();
        let hw = get_hardware_info();
        let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
        compress(
            CompressRequest {
                source: src,
                output: out.clone(),
                format,
                strategy,
                analysis: Some(analysis),
                entry_paths: None,
                cancel: None,
                compute_output_sha256: false,
                crypto: None,
                exclude_junk: false,
            },
            &mut NoopProgress,
        )
        .unwrap()
    })
    .join()
    .unwrap()
}

fn decompress_to_dir(archive: PathBuf, out_dir: PathBuf) -> DecompressResult {
    std::thread::spawn(move || {
        let analysis = analyze_path(&archive).unwrap();
        let hw = get_hardware_info();
        let strategy = determine_decompression_strategy(&analysis, &hw);
        decompress(
            DecompressRequest {
                source: archive,
                output: out_dir,
                strategy,
                cancel: None,
                crypto: None,
            },
            &mut NoopProgress,
        )
        .unwrap()
    })
    .join()
    .unwrap()
}

#[test]
fn zstd_directory_many_small_files_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    make_small_files(&src, 20, 250); // 5000 tiny files

    let archive = dir.path().join("out.tar.zst");
    let r = compress_on_thread(src.clone(), archive.clone(), ArchiveFormat::Zstd);
    assert!(archive.exists());
    assert!(r.compressed_size > 0);
    // No temp tar left behind next to the output
    // (`with_extension` replaces the last extension: out.tar.zst → out.tar.bc_tmp.tar).
    assert!(!dir.path().join("out.tar.bc_tmp.tar").exists());

    let extracted = dir.path().join("extracted");
    let d = decompress_to_dir(archive, extracted.clone());
    assert_eq!(d.file_count, 5000);

    let n = std::fs::read_dir(extracted.join("src"))
        .unwrap()
        .filter_map(|e| e.ok())
        .count();
    assert_eq!(n, 20); // all subdirectories restored

    // Content check: collect-then-unpack used to write silently wrong bytes.
    let restored = std::fs::read_to_string(extracted.join("src/d07/f0123.txt")).unwrap();
    assert_eq!(restored, "hello bear 7-123\n");
}

#[test]
fn zstd_single_file_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("payload.txt");
    std::fs::write(&src, b"bear compress me\n").unwrap();

    let archive = dir.path().join("payload.zst");
    let r = compress_on_thread(src.clone(), archive.clone(), ArchiveFormat::Zstd);
    assert!(r.compressed_size > 0);

    let out_dir = dir.path().join("out");
    decompress_to_dir(archive, out_dir.clone());
    let restored = std::fs::read(out_dir.join("payload")).unwrap();
    assert_eq!(restored, b"bear compress me\n");
}

#[test]
fn bzip2_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("payload.txt");
    let payload: Vec<u8> = (0..100_000).map(|i| (i % 251) as u8).collect();
    std::fs::write(&src, &payload).unwrap();

    let archive = dir.path().join("payload.bz2");
    let r = compress_on_thread(src.clone(), archive.clone(), ArchiveFormat::Bzip2);
    assert!(r.compressed_size > 0);

    let out_dir = dir.path().join("out");
    decompress_to_dir(archive, out_dir.clone());
    let restored = std::fs::read(out_dir.join("payload")).unwrap();
    assert_eq!(restored, payload);
}

/// Regression: an empty (or < 512-byte) raw .zst used to be treated as an
/// *empty tar* by the "try tar first" logic, so decompression "succeeded"
/// with 0 files and the empty output file was lost.
#[test]
fn zstd_empty_single_file_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("empty.txt");
    std::fs::write(&src, b"").unwrap();

    let archive = dir.path().join("empty.zst");
    compress_on_thread(src.clone(), archive.clone(), ArchiveFormat::Zstd);

    let out_dir = dir.path().join("out");
    let d = decompress_to_dir(archive, out_dir.clone());
    assert_eq!(d.file_count, 1);
    let restored = std::fs::read(out_dir.join("empty")).unwrap();
    assert!(restored.is_empty());
}
