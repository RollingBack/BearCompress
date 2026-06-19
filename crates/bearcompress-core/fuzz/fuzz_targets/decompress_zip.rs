#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::{Cursor, Read};

fuzz_target!(|data: &[u8]| {
    // ── ZIP archive parsing (header parsing, file enumeration) ──
    let reader = Cursor::new(data);
    if let Ok(mut archive) = zip::ZipArchive::new(reader) {
        for i in 0..archive.len() {
            // by_index reads the central directory entry → decompresses data
            if let Ok(mut file) = archive.by_index(i) {
                // Test decompression by reading the file contents
                let mut buf = Vec::new();
                let _ = file.read_to_end(&mut buf);
            }
        }
    }

    // ── GBK fallback path (tested inside bearcompress-core's decompress_zip) ──
    // Also test that our encoding_rs fallback doesn't panic on arbitrary names
    let reader2 = Cursor::new(data);
    if let Ok(mut archive2) = zip::ZipArchive::new(reader2) {
        for i in 0..archive2.len() {
            if let Ok(file) = archive2.by_index(i) {
                let raw = file.name_raw();
                let name_str = file.name();
                // Exercise the GBK fallback that bearcompress-core uses
                let gbk = encoding_rs::Encoding::for_label(b"gbk").unwrap_or(encoding_rs::UTF_8);
                let (decoded, _, had_errors) = gbk.decode(raw);
                // name() may contain replacement characters → exercise both paths
                let _ = if had_errors || name_str.contains('\u{FFFD}') {
                    String::from_utf8_lossy(raw).into_owned()
                } else {
                    decoded.into_owned()
                };
            }
        }
    }
});
