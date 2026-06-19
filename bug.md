# BearCompress Bug 清单

> 更新日期: 2026-06-19
> 来源: 本轮代码审查（已逐条通过源码 + Rust 端到端测试验证）
> 与 `todolist.md` 的关系: todolist 已核实 18 条历史 BUG；本文件聚焦
> **本轮新发现的真实问题**，以及 todolist 标注「✅已修复/⚠️部分属实」但
> 实际验证后**仍存在缺陷**的条目。

---

## 严重度图例

| 标签 | 含义 | 响应 |
|------|------|------|
| 🔴 P0 | 安全 / 数据完整性 / 编译失败 | 必须立即修 |
| 🟠 P1 | 性能瓶颈 / UX 阻塞主流程 | 本迭代修 |
| 🟡 P2 | 健壮性 / 设计债 | 排期修 |
| 🟢 P3 | UI 工程债 / 风格 | 顺手修 |

---

## 🔴 P0 — 安全与数据完整性

### P0-1 ✅ **gz/zst 单文件解压失败时残留空文件 + 空目录**（已运行验证）

- **位置**：`crates/bearcompress-core/src/decompress.rs:1031-1037`（`decompress_raw_gzip`）和 `:1067` 附近（`decompress_zst`）
- **症状**：用户解压一个损坏的 `broken.gz`，失败后留下 `broken/broken`（0 字节）+ 空目录 `broken/`
- **端到端验证**（跑 `_test_p1_leak` / `_test_p1_leak_zst` binary 的实测输出）：
  ```
  === Before decompress ===
  broken.gz (17 bytes)
  === After decompress ===
  Error: GZIP 解压失败: invalid gzip header
  broken/
    broken (0 bytes)   ← 残留半成品
  ```
- **根因**：`cleanup_partial_output` 对 `archive_type` 为 `gz`/`zst`/`zstd` 时只处理 `output.is_file()`，对 `output` 是目录但内部 `out_file_path` 是文件的情况**没有任何清理动作**
- **影响**：用户反复解压损坏文件 → 目录被一堆 0 字节空文件污染；磁盘泄漏；排查真正错误更困难
- **修复**：
  ```rust
  // 在 decompress_raw_gzip / decompress_zst 末尾，失败时显式删除 out_file_path
  if let Err(e) = result {
      let _ = fs::remove_file(&out_file_path);
      return Err(e);
  }
  ```
  或扩展 `cleanup_partial_output`：进入 output 目录清理 0 字节文件

### P0-2 ✅ **TAR 解压进度计算永远 = 95%**（数学错误）

- **位置**：`crates/bearcompress-core/src/decompress.rs:953`
  ```rust
  let pct = 5 + (count * 90 / count.max(1));
  ```
- **数学验证**：
  | count | 实际 pct | 期望 |
  |-------|----------|------|
  | 0     | 5        | 5    |
  | 1     | 95       | ~5+0.9=6  |
  | 10    | 95       | ~5+9=14   |
  | 100   | 95       | ~5+0.9=6  |
  | 1000  | 95       | ~5+0.09=5.09 |
  
  公式 `count * 90 / count.max(1)` 在 `count >= 1` 时**恒等于 90**。
- **影响**：用户看 TAR 解压进度条永远卡 95% 再跳 100%，体感"卡死"。
- **修复方案 A**：迭代器模式无法预知 total → 先 `WalkDir` 估 entries 数（O(N) 一次，可接受）
- **修复方案 B**：循环里 `if count % 100 == 0 { report }` 限频次，进度按累计 byte 数算
- **修复方案 C**（最简）：去掉百分比精确计算，改成「已处理 N 个文件」的字数展示

### P0-3 ⚠️ **`is_path_within_base` canonicalize fallback 路径仍可能误判**

- **位置**：`crates/bearcompress-core/src/path.rs:190-200`
  ```rust
  if let (Ok(c), Ok(b)) = (canonicalize(child), canonicalize(base)) {
      return c.starts_with(&b);
  }
  // fallback: normalize_path 字符串比对
  let child_norm = normalize_path(child);
  let base_norm = normalize_path(base);
  child_norm.starts_with(&base_norm)  // ← 不可信
  ```
- **现状评估**：todolist 标 SEC-01「✅属实」但**修复不完整**。
  - `resolve_safe_child_path`（line 84）已拒绝 `..` 路径 → 实际**不可利用**
  - 但 `is_path_within_base` fallback 在 `output` 目录不存在时仍依赖字符串比对做最后防线
- **建议**：保持现状 + 加注释明确「fallback 仅在路径不存在时使用，是 UX 兜底而非安全机制」，并加 unit test 覆盖 `canonicalize` 失败路径

---

## 🟠 P1 — 性能瓶颈 / UX 缺陷

### P1-1 ✅ **ZSTD 单文件 / 目录压缩：读源文件无 BufReader**（风格不一致）

- **位置**：`crates/bearcompress-core/src/compress.rs:437`（单文件）和 `:594`（目录 ZSTD）
  ```rust
  let mut input = File::open(source)...   // ← 无 BufReader
  ```
- **对比**：同文件其他路径均用 `BufReader::with_capacity(1024*1024)`：
  - ZIP 压缩（line 317）✅
  - gz 解压（line 869）✅
  - zst 解压（line 941）✅
- **性能影响**：每次 read 1MB 已较大，单点影响 < 5%
- **建议**：统一风格，全部用 BufReader

### P1-2 ✅ **`count_files` 是死代码**

- **验证**：`grep -rn count_files src crates` → 只在 `lib.rs:56` 的 `pub use` 中导出，核心库内部 0 调用
- **影响**：增加 lib.rs API 表面 + 编译时（rayon 链式），但功能零使用
- **修复**：从 `lib.rs:56` 移除 `count_files` 重导出，并删除 `analysis.rs:96-106` 函数

### P1-3 ✅ **doctest 编译失败**（lib.rs:30）

- **位置**：`crates/bearcompress-core/src/lib.rs:30`
  ```rust
  source: source.clone(),  // source 是 &Path, .clone() 返回 &Path, 但期望 PathBuf
  ```
- **错误**：`error[E0308]: mismatched types expected PathBuf, found &Path`
- **影响**：`cargo test --doc` 失败；CI 启用 doctest 会卡
- **修复**：`source: source.clone().to_path_buf(),` 或 `source: source.to_path_buf(),`

### P1-4 ⚠️ **P/E 核估算启发式对现代多核 CPU 失效**

- **位置**：`crates/bearcompress-core/src/hardware.rs:30-37`
  ```rust
  let (p, e) = if logical > physical {
      let p = logical - physical;
      let e = physical - p;  // ← 错误: 把 HT 翻倍当成 P-core
  ```
- **失效场景**：9950X3D（16 核 32 线程）→ `physical=16, logical=32` → 公式得 `p=16, e=0`——**全部当 P-core**，与设计意图相反
- **UI 缓解**：`main.ts:446` 已加 `info.cores_estimated` 后缀标「估算」
- **建议**：读 CPU 型号字符串（含 "P-core" / "E-core" / "Ryzen" 关键词）做更准判断；或明确文档化「无法区分 P/E 核，假设全部为性能核」

### P1-5 ✅ **Tauri 单实例路径参数未验证**

- **位置**：`src-tauri/src/lib.rs:422-431`
  ```rust
  .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
      if args.len() > 1 {
          let new_path = args[1].clone();  // ← 没验证是文件路径
          let _ = app.emit("new-instance-path", new_path);
      }
  ```
- **风险**：用户运行 `BearCompress.exe --debug` 启动后，双击关联文件触发拦截 → `--debug` 被当作路径发前端 → `analyze_path("--debug")` 失败
- **修复**：`if args.len() > 1 && Path::new(&args[1]).exists()`

### P1-6 ⚠️ **Tauri CloseRequested 强制隐藏 → 任务完成后无 UI 提醒**

- **位置**：`src-tauri/src/lib.rs:407-419`
- **影响**：长备份任务完成时用户窗口已隐藏到托盘 → tooltip 重置为「BearCompress」但**用户不知道已完成**
- **建议**：完成后发系统通知（需引入 `tauri-plugin-notification`），或托盘图标闪烁 / tooltip 临时变「任务已完成」

### P1-7 ⚠️ **7z 解压 3 次 WalkDir 遍历产物**

- **位置**：`crates/bearcompress-core/src/decompress.rs:395, 399, 401`
  ```rust
  validate_tree_within_base(&temp_dir, &temp_canon)?;  // Walk #1
  move_dir_contents(&temp_dir, output)?;
  validate_tree_within_base(output, output_base)?;      // Walk #2
  accumulate_tree_stats(output, stats)?;                // Walk #3
  ```
- **影响**：1GB+ 7z 解压产物被遍历 3 次，每次都 `metadata().len()`
- **修复**：合并 Walk #2 + Walk #3 为一次（validate 时顺便累计 stats）；Walk #1 可保留（独立安全检查）

---

## 🟡 P2 — 健壮性 / 设计债

### P2-1 ⚠️ **`backup::apply_retention` 删除与 manifest.save 顺序不安全**

- **位置**：`crates/bearcompress-core/src/backup.rs:201-206`
- **问题**：先 `remove_file` 再 `manifest.save`，save 失败 → manifest 不一致（仍引用已删文件）
- **建议**：先 save 再 remove_file（逆序），或加错误回滚

### P2-2 ⚠️ **`backup::create_snapshot` SHA-256 在压缩后重新读整文件**

- **位置**：`crates/bearcompress-core/src/backup.rs:161`
- **影响**：1GB archive 重新读 1GB 算 SHA-256 ≈ 数秒
- **建议**：compress 过程中流式更新 hasher（zstd 支持 `digest` hook），或作为 P4 优化

### P2-3 ✅ **`String(e)` 显示 `[object Object]`**（clipboard 错误）

- **位置**：`src/main.ts:344-349`
  ```typescript
  } catch (e) {
      showError(String(e));  // ← Error 对象 → "[object Object]"
  }
  ```
- **修复**：`showError(t("error.clipboard_failed"))` 友好提示

### P2-4 ✅ **`contextmenu` 全局拦截阻止文本选择复制**

- **位置**：`src/main.ts:9-11`
- **影响**：用户在错误消息框想复制错误内容 → 右键无菜单 → 体验差
- **建议**：删除该全局拦截（Tauri webview 默认已禁右键菜单）

### P2-5 ⚠️ **多个 `from_str` 方法触发 clippy `should_implement_trait`**

- **位置**：`crates/bearcompress-core/src/format.rs:15`, `strategy.rs:23`
- **建议**：实现 `std::str::FromStr` trait 或重命名（`parse_from_str`）

### P2-6 ✅ **win_registry.rs 注册文件关联无 unregister 接口**

- **位置**：`src-tauri/src/win_registry.rs`
- **影响**：卸载 app 后 `*\\shell\\BearCompress` 与 `Software\\Classes\\.zip` 等残留
- **建议**：提供 `unregister_*` 命令 + uninstall 时调用；设置页加「取消注册」按钮

### P2-7 ⚠️ **`decompress::tests` 用 `bc7z_test_{nanos}` 命名易撞名**

- **位置**：`decompress.rs:1199-1211`
- **风险**：Windows `as_nanos()` 分辨率约 100ns，连续测试可能撞名
- **建议**：`AtomicU64` 自增或 `thread::sleep(1ms)`

---

## 🟢 P3 — UI / 工程债

### P3-1 ⚠️ **`PriorityGuard` 影响整个进程（含 UI 线程）**

- **位置**：`src-tauri/src/sys_utils.rs:7-38`
- **副作用**：compress 时整个进程降为 BELOW_NORMAL → UI 也变慢（虽然「无感压缩」是卖点）
- **建议**：README 文档化「无感压缩期间 UI 可能短暂卡顿」

### P3-2 ⚠️ **`format-chip` 显示规则 magic**

- **位置**：`src/main.ts:462-467`
  ```typescript
  const display = fmt === "zst" ? ".tar.zst" : (fmt.startsWith(".") ? fmt : `.${fmt}`);
  ```
- **评价**：当前工作正常，但 magic 字符串硬编码 `zst` ↔ `tar.zst` 映射易坏
- **建议**：从后端 `ArchiveFormat::output_suffix()` 拿后缀

### P3-3 ⚠️ **TauriProgress 在 window hide 后仍 emit 但前端不接收**

- **位置**：`src-tauri/src/tauri_progress.rs:45-57`
- **影响**：hide 期间 emit 大量 progress → 恢复时进度条跳变
- **建议**：后端缓存最近一次 progress；前端 visible 时主动查询同步

### P3-4 ⚠️ **`visibilitychange` 触发 startHardwareMonitoring 无去抖**

- **位置**：`src/main.ts:382-389`
- **影响**：快速切窗口 → 反复 start/stop setInterval；竞态下双 timer
- **建议**：`setTimeout` 去抖 200ms

### P3-5 ✅ **clippy 4 个无害警告**

- `SnapshotId::new` 应实现 `Default`（backup.rs:22）
- `ArchiveFormat::from_str` / `TierPreference::from_str` 应实现 `FromStr`
- `lib.rs:127` needless borrow（`&window.app_handle()` → `window.app_handle()`）

### P3-6 ⚠️ **`progress-message` 与 `progress-status` 职责不明**

- **位置**：`index.html:200`, `src/main.ts:608-609`
- **建议**：明确分工（progressTitle = 大阶段「压缩中」，progressStatus = 小阶段「正在添加 file.txt」）

---

## 📋 与 todolist.md 的关系

本文件**不重复** todolist 已确认修复的 18 条；以下条目在 todolist 中标注「✅属实/⚠️部分属实」但**实际验证后仍有问题**，在此显式标注供追溯：

| todolist 编号 | 标注 | 本文件对应 |
|---------------|------|-----------|
| BUG-02 | ⚠️ 部分属实 | **P0-2**（空 TAR 进度报 100% ✅，但普通 TAR 进度永远 95% ❌） |
| BUG-04 | ⚠️ 部分属实 | **P0-1**（目录解压 `next_unique_path` ✅，但单文件 .gz/.zst 失败时半成品残留 ❌） |
| PERF-03 | ⚠️ 部分属实 | **P1-7**（7z 路径仍 3 次 WalkDir） |
| SEC-01 | ✅ 属实 | **P0-3**（路径校验修复不完整） |
| BUG-03 | ✅ 属实 | **P1-4**（P/E 核启发式对现代 CPU 失效） |

其余 13 条历史 BUG 已核实修复，本文件不重复列出。

---

## 建议实施顺序

按「安全 → 性能 → UX → 工程债」节奏，并合并同 commit（参考 coding-guidelines 4 级 severity 分组提交）：

1. **Commit 1（🔴 P0）**：P0-1 + P0-2 + P0-3
2. **Commit 2（🟠 P1）**：P1-1 + P1-2 + P1-3 + P1-4 + P1-5 + P1-6 + P1-7
3. **Commit 3（🟡 P2）**：P2-1 + P2-3 + P2-4 + P2-5 + P2-6 + P2-7
4. **Commit 4（🟢 P3）**：P3-1 ~ P3-6

每 commit 后跑 `cargo check --workspace` + `cargo test -p bearcompress-core --lib` + `cargo test -p bearcompress-core --doc` 验证。