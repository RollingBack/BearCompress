#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::Read;

fuzz_target!(|data: &[u8]| {
    let dir = std::env::temp_dir().join(format!(
        "fuzz_bc_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&dir);

    // Write fuzz data as a file for archive readers that need File (not Cursor)
    let input = dir.join("fuzz_input");
    let _ = std::fs::write(&input, data);
    let output = dir.join("out");
    let _ = std::fs::create_dir_all(&output);

    // ── Try as raw ZSTD single-file decompression ──
    {
        let f = std::fs::File::open(&input).ok();
        if let Some(file) = f {
            let reader = std::io::BufReader::new(file);
            if let Ok(mut decoder) = zstd::stream::read::Decoder::new(reader) {
                let mut buf = Vec::new();
                let _ = decoder.read_to_end(&mut buf);
            }
        }
    }

    // ── Try as raw GZIP decompression ──
    {
        let f = std::fs::File::open(&input).ok();
        if let Some(file) = f {
            let mut decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
            let mut buf = Vec::new();
            let _ = decoder.read_to_end(&mut buf);
        }
    }

    // ── Try as raw XZ decompression ──
    {
        let f = std::fs::File::open(&input).ok();
        if let Some(file) = f {
            { let mut decoder = xz2::read::XzDecoder::new(std::io::BufReader::new(file));
                let mut buf = Vec::new();
                let _ = decoder.read_to_end(&mut buf);
            }
        }
    }

    // ── Try as ZIP decompression (the full API path) ──
    {
        let f = std::fs::File::open(&input).ok();
        if let Some(file) = f {
            let reader = std::io::BufReader::new(file);
            if let Ok(mut archive) = zip::ZipArchive::new(reader) {
                for i in 0..archive.len() {
                    if let Ok(mut file) = archive.by_index(i) {
                        // Check enclosed_name path sanitization
                        let _ = file.enclosed_name();
                        let _ = file.name();
                        let mut buf = Vec::new();
                        let _ = file.read_to_end(&mut buf);
                    }
                }
            }
        }
    }

    // ── Test zip-bomb detection: track total output size ──
    // This is handled inside bearcompress-core's decompress_zip,
    // but we exercise the raw zip crate to ensure zip bombs don't OOM
    {
        let f = std::fs::File::open(&input).ok();
        if let Some(file) = f {
            let reader = std::io::BufReader::new(file);
            if let Ok(mut archive) = zip::ZipArchive::new(reader) {
                let mut total_written: u128 = 0;
                let max_output: u128 = 10 * 1024 * 1024 * 1024; // 10 GB cap
                for i in 0..archive.len() {
                    if let Ok(mut file) = archive.by_index(i) {
                        let mut chunk = [0u8; 8192];
                        loop {
                            match file.read(&mut chunk) {
                                Ok(0) => break,
                                Ok(n) => {
                                    total_written = total_written.saturating_add(n as u128);
                                    if total_written > max_output {
                                        break; // zip bomb detected — stop reading
                                    }
                                }
                                Err(_) => break,
                            }
                        }
                    }
                    if total_written > max_output {
                        break;
                    }
                }
            }
        }
    }

    // Clean up
    let _ = std::fs::remove_dir_all(&dir);
});
