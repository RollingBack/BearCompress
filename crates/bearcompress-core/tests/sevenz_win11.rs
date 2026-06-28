//! Compare compression approaches for single-file 7z
use std::io::Write;
use sevenz_rust::{SevenZArchiveEntry, SevenZWriter};

#[test]
fn compare_single_file_7z_compression() {
    let dir = tempfile::tempdir().unwrap();

    // Create a moderately sized file (not trivially compressible)
    let data: Vec<u8> = (0..1_000_000u32).flat_map(|i| {
        let bytes = i.to_le_bytes();
        let pattern = [bytes[0] ^ 0xAA, bytes[1] ^ 0x55, bytes[2], bytes[3]];
        [pattern, pattern, pattern, pattern, [0x00, 0xFF, 0x00, 0xFF]].concat()
    }).collect();
    // ~20MB of mixed entropy data

    let src = dir.path().join("data.bin");
    std::fs::write(&src, &data).unwrap();
    let src_size = data.len();

    // Approach A: push_source_path (old code)
    let out_a = dir.path().join("a_push_source.7z");
    let _ = std::fs::remove_file(&out_a);
    {
        let mut w = SevenZWriter::create(&out_a).unwrap();
        let lzma: sevenz_rust::SevenZMethodConfiguration =
            sevenz_rust::lzma::LZMA2Options::with_preset(5).into();
        w.set_content_methods(vec![lzma]);
        w.push_source_path(&src, |_| true).unwrap();
        w.finish().unwrap();
    }
    let sz_a = std::fs::metadata(&out_a).unwrap().len();

    // Approach B: push_archive_entry (new code)
    let out_b = dir.path().join("b_push_entry.7z");
    let _ = std::fs::remove_file(&out_b);
    {
        let mut w = SevenZWriter::create(&out_b).unwrap();
        let lzma: sevenz_rust::SevenZMethodConfiguration =
            sevenz_rust::lzma::LZMA2Options::with_preset(5).into();
        w.set_content_methods(vec![lzma]);
        let name = src.file_name().unwrap().to_string_lossy().to_string();
        w.push_archive_entry(
            SevenZArchiveEntry::from_path(&src, name),
            Some(std::fs::File::open(&src).unwrap()),
        ).unwrap();
        w.finish().unwrap();
    }
    let sz_b = std::fs::metadata(&out_b).unwrap().len();

    println!("Source: {} bytes", src_size);
    println!("A (push_source_path): {} bytes ({:.1}%)", sz_a, sz_a as f64 / src_size as f64 * 100.0);
    println!("B (push_archive_entry): {} bytes ({:.1}%)", sz_b, sz_b as f64 / src_size as f64 * 100.0);

    // Both should produce similar sizes (within 1%)
    let diff_pct = (sz_a as i64 - sz_b as i64).abs() as f64 / src_size as f64 * 100.0;
    assert!(diff_pct < 1.0, "Compression approaches differ by {:.1}%", diff_pct);

    // Both should compress significantly (at least 5% reduction)
    let ratio_a = sz_a as f64 / src_size as f64;
    let ratio_b = sz_b as f64 / src_size as f64;
    assert!(ratio_a < 0.95, "push_source_path ratio {:.1}% is too high", ratio_a * 100.0);
    assert!(ratio_b < 0.95, "push_archive_entry ratio {:.1}% is too high", ratio_b * 100.0);
}
