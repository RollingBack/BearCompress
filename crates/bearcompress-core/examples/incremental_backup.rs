//! 增量备份示例：创建快照 → 校验 → 保留策略
//!
//! ```text
//! cargo run -p bearcompress-core --example incremental_backup -- ./data ./backup-repo [keep_latest:N]
//! ```

use bearcompress_core::{
    apply_retention, create_snapshot, verify_snapshot, FnProgress, RetentionPolicy,
    TierPreference,
};
use std::env;
use std::path::Path;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("用法: incremental_backup <源路径> <仓库目录> [keep_latest:N|keep_days:N]");
        std::process::exit(1);
    }

    let source = Path::new(&args[1]);
    let repo = Path::new(&args[2]);

    let mut progress = FnProgress::new(|p| {
        println!("  [{:.0}%] {}", p.percentage, p.message.key);
    });

    println!("=== 创建备份快照 ===");
    match create_snapshot(repo, source, TierPreference::Auto, &mut progress) {
        Ok(meta) => {
            println!("快照 ID: {}", meta.id.0);
            println!("Archive: {}", meta.archive_path);
            println!("SHA256: {}", meta.sha256);
            println!(
                "大小: {} -> {} 字节",
                meta.original_size, meta.compressed_size
            );
            let ok = verify_snapshot(&meta).unwrap_or(false);
            println!("校验: {}", if ok { "通过" } else { "失败" });
        }
        Err(e) => {
            eprintln!("快照失败: {e}");
            std::process::exit(1);
        }
    }

    if args.len() >= 4 {
        let policy = parse_policy(&args[3]);
        println!("\n=== 应用保留策略 ===");
        match apply_retention(repo, policy) {
            Ok(removed) => println!("已清理 {} 个过期快照", removed.len()),
            Err(e) => eprintln!("保留策略失败: {e}"),
        }
    }
}

fn parse_policy(s: &str) -> RetentionPolicy {
    if let Some(n) = s.strip_prefix("keep_latest:") {
        RetentionPolicy::KeepLatest(n.parse().unwrap_or(5))
    } else if let Some(n) = s.strip_prefix("keep_days:") {
        RetentionPolicy::KeepDays(n.parse().unwrap_or(30))
    } else {
        RetentionPolicy::KeepLatest(5)
    }
}
