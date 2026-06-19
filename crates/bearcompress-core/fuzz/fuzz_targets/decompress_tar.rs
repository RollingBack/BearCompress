#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    // ── Try as TAR + GZIP ──
    {
        let cursor2 = Cursor::new(data);
        { let mut decoder = flate2::read::GzDecoder::new(cursor2);
            let mut archive = tar::Archive::new(decoder);
            // Collect all entries (this is what bearcompress-core does)
            if let Ok(entries) = archive.entries() {
                for entry in entries.flatten() {
                    let _ = entry.path();
                    let _ = entry.header().entry_type();
                    let _ = entry.header().size();
                }
            }
        }
    }

    // ── Try as TAR + XZ ──
    {
        let cursor2 = Cursor::new(data);
        { let mut decoder = xz2::read::XzDecoder::new(cursor2);
            let mut archive = tar::Archive::new(decoder);
            if let Ok(entries) = archive.entries() {
                for entry in entries.flatten() {
                    let _ = entry.path();
                }
            }
        }
    }

    // ── Try as TAR + ZSTD ──
    {
        let cursor2 = Cursor::new(data);
        if let Ok(decoder) = zstd::stream::read::Decoder::new(cursor2) {
            let mut archive = tar::Archive::new(decoder);
            if let Ok(entries) = archive.entries() {
                for entry in entries.flatten() {
                    let _ = entry.path();
                }
            }
        }
    }

    // ── Try as raw TAR ──
    {
        let cursor2 = Cursor::new(data);
        let mut archive = tar::Archive::new(cursor2);
        if let Ok(entries) = archive.entries() {
            for entry in entries.flatten() {
                let _ = entry.path();
            }
        }
    }
});
