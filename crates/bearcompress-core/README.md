# bearcompress-core

ZSTD 优先的压缩/解压核心库，可用于桌面工具、备份软件或 CLI。不依赖 Tauri / GUI。

## 特性

- **ZSTD 默认**：单文件 → `.zst`，目录 → `.tar.zst`
- **硬件感知三档策略**：极速 / 正常 / 极限（含 Auto）
- **协作式取消与暂停**：文件边界检查，单文件流式仅支持取消
- **路径安全**：统一 `resolve_safe_child_path`，7z 临时目录解压
- **可嵌入**：纯 Rust API + 进度回调，适合备份场景二次集成

## 依赖

在 workspace 或项目的 `Cargo.toml` 中：

```toml
bearcompress-core = { path = "../crates/bearcompress-core" }
```

## 快速上手（备份）

```rust
use std::path::Path;
use bearcompress_core::{
    analyze_path, compress, determine_compression_strategy, get_hardware_info,
    resolve_output_path, ArchiveFormat, CompressRequest, FnProgress, TierPreference,
};

let source = Path::new("/data/projects");
let analysis = analyze_path(source)?;
let hw = get_hardware_info();
let strategy = determine_compression_strategy(&analysis, &hw, TierPreference::Auto);
let output = resolve_output_path(source, None, true, Some(ArchiveFormat::Zstd))?;

let mut progress = FnProgress::new(|p| {
    println!("{}% {}", p.percentage as u32, p.message);
});

let result = compress(
    CompressRequest {
        source: source.to_path_buf(),
        output,
        format: ArchiveFormat::Zstd,
        strategy,
        analysis: Some(analysis),
        entry_paths: None, // 或预 collect_entries 避免二次 WalkDir
        cancel: None,
    },
    &mut progress,
)?;

println!("{}", result.summary());
```

## 示例

```bash
# 备份快照
cargo run -p bearcompress-core --example backup_snapshot -- ./my-data

# ZIP vs TAR.ZST 基准
cargo run -p bearcompress-core --example benchmark_formats -- ./my-data
```

## 主要 API

| 模块 | 说明 |
|------|------|
| `analyze_path` | 扫描文件/目录大小与数量 |
| `compress` / `decompress` | 压缩与解压入口 |
| `determine_compression_strategy` | 根据硬件与偏好生成策略 |
| `resolve_output_path` | 推断输出路径（含防覆盖编号） |
| `CancelToken` | 协作式取消/暂停 |
| `FnProgress` / `NoopProgress` | 进度回调 |

## 格式

| 格式 | 单文件后缀 | 目录后缀 |
|------|-----------|---------|
| ZSTD | `.zst` | `.tar.zst` |
| ZIP | `.zip` | `.zip` |
| 7z | `.7z` | `.7z` |
| TAR.GZ | `.gz` / `.tar.gz` | `.tar.gz` |

## 增量备份

```rust
use bearcompress_core::{
    apply_retention, create_snapshot, verify_snapshot, FnProgress,
    RetentionPolicy, TierPreference,
};

let meta = create_snapshot(
    Path::new("./backup-repo"),
    Path::new("./data"),
    TierPreference::Auto,
    &mut FnProgress::new(|p| println!("{}%", p.percentage as u32)),
)?;
assert!(verify_snapshot(&meta)?);
apply_retention(Path::new("./backup-repo"), RetentionPolicy::KeepLatest(5))?;
```

```bash
cargo run -p bearcompress-core --example incremental_backup -- ./data ./backup-repo keep_latest:5
```

## 设计说明

- 目录 ZSTD 采用**两阶段**：临时 TAR（逐文件进度）→ 多线程 ZSTD，解耦 TAR 瓶颈与 ZSTD 并行。
- 7z 压缩通过 `LZMA2Options::with_preset(level)` 接入三档策略（0–9）。
- 桌面端任务进行中可**隐藏到托盘**，任务栏/托盘 tooltip 显示进度。

## License

MIT
