# Rust 编译加速 - BearCompress 实测记录

## 环境

- Windows 10/11 + git-bash
- rustc 1.96.0 (stable, x86_64-pc-windows-msvc)
- 项目: BearCompress（Tauri 2 + 50+ Rust 依赖，含 zstd/walkdir/flate2/xz2/tauri）

## 实测数据（同一台机器，clean target 后）

| 配置 | release 冷编译 | dev 增量编译 | cargo check |
|---|---:|---:|---:|
| **基线**（无 .cargo/config.toml） | **60s** | ~4s | ~0.4s |
| `codegen-units=256` + `debug=1`（dev 档） | 60s（release 无影响） | **~2s** | ~0.4s |
| `linker = "rust-lld.exe"` | 117s ❌（MSVC link.exe 反而更快） | ~4s | ~0.4s |
| `rustc-wrapper = "sccache"`（冷启动） | 123s ❌ | n/a | n/a |
| `sccache`（热缓存 + clean target） | 111s ❌ | n/a | n/a |

## 结论

**Windows MSVC 上 sccache 和 rust-lld 都不划算**：

- **sccache**：wrapper 每次 rustc 调用引入 ~50-100ms 开销。BearCompress 有 400+ crates，单次 clean build 多花 20-40s。**冷缓存时净亏损**。热缓存时仍要重新跑 rustc（虽然输出从缓存读），加上 wrapper 开销，几乎和直接编译一样慢。**只在 CI/多机环境有用**。
- **rust-lld**：Windows MSVC 上对中等大小的 Rust binary（100-200 crates）反而比 MSVC 自带 `link.exe` 慢 2 倍。可能 LTO 时才能体现优势，但 release 档默认 `lto = "thin"` 已经够用。
- **dev 档 codegen-units=256 + debug=1**：是真正的免费午餐，**dev 增量编译从 ~4s 降到 ~2s**。

## 实际配置（`.cargo/config.toml`）

```toml
[profile.dev]
codegen-units = 256
debug = 1
```

不做其他改动，保持 rustc 默认行为。

## 加速开发期的实用建议

| 场景 | 命令 | 耗时 |
|---|---|---:|
| 日常改 Rust 代码 | `cargo check --manifest-path src-tauri/Cargo.toml` | ~0.4s |
| 改了 Rust 想跑一下 | `cargo build --manifest-path src-tauri/Cargo.toml` | ~2-4s（增量） |
| 改 TS / CSS | `npm run dev`（Vite HMR，秒级） | < 1s |
| 准备 release 包 | `cargo build --release --manifest-path src-tauri/Cargo.toml` | ~60s（首次） |
| **复用 cargo 自带 target/ 缓存的开发循环** | 上面任意 | 增量时间 |

**核心原则**：

1. **开发期首选 `cargo check`**——不生成机器码、不链接，是 `cargo build` 的 5-10 倍速度
2. **TS 改动用 Vite HMR**——不要重启 Rust
3. **release 档只在打 release 包时才用**——平时没必要
4. **cargo 自带的 incremental cache 已经很好用**——别 `cargo clean`，除非依赖改了

## 如果将来项目变大（>200 crates）

可以重新评估：
- 拆分 workspace（每个 module 独立 crate）—— 增量从 2s → 0.5s
- CI 上启用 sccache + 共享缓存（S3 backend）—— CI cold build 60s → 15s
- 真要上 sccache 时配 `.cargo/sccache.conf.toml` 用本地磁盘 + 1-2GB 上限

## 已知陷阱

- `cargo clean` 会清空 target/ 但**不会**清 sccache 磁盘缓存（默认 `~/.cache/sccache`）
- `codegen-units=256` 让 LLVM 后端并行，**对小 crate** 反而可能略慢（并行启动开销 > 收益），只对大 crate 显著。如果以后发现某些 crate 反而更慢，可以试 64 或 128。
- `debug=1` 只在 dev 档生效，release 档不受影响
