
use bearcompress_core::compress;
use bearcompress_core::{ArchiveFormat, CompressionTier, TierPreference, StrategyReport, Progress, ArchiveCrypto};
use bearcompress_core::i18n_message::I18nMessage;
use std::path::Path;
use std::sync::mpsc;

fn main() {
    let src = Path::new(r"D:\KaTrain.exe");
    let out = Path::new(r"D:	est_single.7z");
    let _ = std::fs::remove_file(out);

    let strategy = bearcompress_core::CompressionStrategy {
        compression_level: 5,
        ..Default::default()
    };

    let req = bearcompress_core::CompressRequest {
        source: src.to_path_buf(),
        output: out.to_path_buf(),
        format: ArchiveFormat::SevenZ,
        tier: TierPreference::Normal,
        strategy,
        cancel: None,
        compute_output_sha256: false,
    };

    let (tx, rx) = mpsc::channel();
    let result = compress(&req, &mut |p: Progress| {
        let _ = tx.send(p);
    }, None::<fn(&bearcompress_core::CancelToken) -> ()>);
    println!("Compress result: {:?}", result);
    println!("File size: {:?}", std::fs::metadata(out).map(|m| m.len()));
}
