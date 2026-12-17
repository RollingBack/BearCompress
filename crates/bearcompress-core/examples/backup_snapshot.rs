//! 备份快照示例：扫描目录 → 硬件感知策略 → ZSTD 打包 → 进度回调
//!
//! 运行：
//! ```text
//! cargo run -p bearcompress-core --example backup_snapshot -- /path/to/data [/path/to/output.tar.zst]
//! ```

use bearcompress_core::{
    analyze_path, compress, determine_compression_strategy, get_hardware_info, resolve_output_path,
    ArchiveFormat, CompressRequest, FnProgress, TierPreference,
};
use std::env;
use std::path::Path;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: backup_snapshot <源目录> [输出路径]");
        eprintln!("示例: backup_snapshot ./projects ./backup/projects.tar.zst");
        std::process::exit(1);
    }

    let source = Path::new(&args[1]);
    let explicit_output = args.get(2).map(|s| s.into());

    if !source.exists() {
        eprintln!("源路径不存在: {}", source.display());
        std::process::exit(1);
    }

    println!("=== BearCompress 备份快照 ===");
    println!("源: {}", source.display());

    let analysis = match analyze_path(source) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("扫描失败: {e}");
            std::process::exit(1);
        }
    };

    println!(
        "文件: {} 个, 目录: {} 个, 总大小: {} 字节",
        analysis.file_count, analysis.dir_count, analysis.total_size
    );

    let hw = get_hardware_info();
    let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
    println!(
        "策略: {}, ZSTD level {}, {} 线程",
        strategy.tier.i18n_key(), strategy.zstd_level, strategy.threads
    );

    let output = match resolve_output_path(
        source,
        explicit_output,
        true,
        Some(ArchiveFormat::Zstd),
    ) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("输出路径解析失败: {e}");
            std::process::exit(1);
        }
    };

    println!("输出: {}", output.display());

    let entry_paths = if analysis.is_single_file {
        None
    } else {
        Some(bearcompress_core::collect_entries(source))
    };

    let request = CompressRequest {
        source: source.to_path_buf(),
        output: output.clone(),
        format: ArchiveFormat::Zstd,
        strategy,
        analysis: Some(analysis),
        entry_paths,
        cancel: None,
        compute_output_sha256: false,
        crypto: None,
        exclude_junk: false,
    };

    let mut progress = FnProgress::new(|p| {
        if p.is_indeterminate {
            println!("  … {}", p.message.key);
        } else {
            println!("  [{:.0}%] {}", p.percentage, p.message.key);
        }
    });

    match compress(request, &mut progress) {
        Ok(result) => {
            println!("\n{}", result.summary());
        }
        Err(e) => {
            eprintln!("备份失败: {e}");
            std::process::exit(1);
        }
    }
}
