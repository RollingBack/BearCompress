//! 格式对比基准：同数据集 ZIP vs TAR.ZST 耗时与体积
//!
//! 运行：
//! ```text
//! cargo run -p bearcompress-core --example benchmark_formats -- /path/to/testdir
//! ```

use bearcompress_core::{
    analyze_path, compress, determine_compression_strategy, get_hardware_info,
    ArchiveFormat, CompressRequest, NoopProgress, TierPreference,
};
use std::env;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn bench_format(
    source: &Path,
    output: &PathBuf,
    format: ArchiveFormat,
    analysis: &bearcompress_core::FileAnalysis,
) -> Result<(u64, f64), String> {
    let hw = get_hardware_info();
    let strategy = determine_compression_strategy(analysis, &hw, TierPreference::Normal);

    let request = CompressRequest {
        source: source.to_path_buf(),
        output: output.clone(),
        format,
        strategy,
        analysis: Some(analysis.clone()),
        entry_paths: Some(bearcompress_core::collect_entries(source)),
        cancel: None,
        compute_output_sha256: false,
        crypto: None,
        exclude_junk: false,
    };

    let start = Instant::now();
    compress(request, &mut NoopProgress).map_err(|e| e.to_string())?;
    let elapsed = start.elapsed().as_secs_f64();
    let size = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
    let _ = std::fs::remove_file(output);
    Ok((size, elapsed))
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: benchmark_formats <测试目录>");
        std::process::exit(1);
    }

    let source = Path::new(&args[1]);
    if !source.is_dir() {
        eprintln!("请提供有效目录: {}", source.display());
        std::process::exit(1);
    }

    let analysis = analyze_path(source).expect("analyze");
    let parent = source.parent().unwrap_or(Path::new("."));
    let stem = source
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("bench");

    println!("=== BearCompress 格式基准 ===");
    println!("数据集: {} ({} 文件, {} 字节)", source.display(), analysis.file_count, analysis.total_size);
    println!();

    let zip_out = parent.join(format!("{stem}.bench.zip"));
    let zst_out = parent.join(format!("{stem}.bench.tar.zst"));

    print!("ZIP … ");
    match bench_format(source, &zip_out, ArchiveFormat::Zip, &analysis) {
        Ok((size, secs)) => println!("{size} 字节, {secs:.2}s"),
        Err(e) => println!("失败: {e}"),
    }

    print!("TAR.ZST … ");
    match bench_format(source, &zst_out, ArchiveFormat::Zstd, &analysis) {
        Ok((size, secs)) => println!("{size} 字节, {secs:.2}s"),
        Err(e) => println!("失败: {e}"),
    }
}
