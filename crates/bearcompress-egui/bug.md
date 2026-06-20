# BearCompress-egui 代码核查 Bug 列表

**日期**: 2026-06-20
**范围**: `crates/bearcompress-egui/` — 8 个 .rs 文件，2547 行，16 种语言
**基线**: `cargo check` 通过 | `cargo test` → 0 tests

---

## P0 — 功能性 Bug

### BUG-01 — 线程 panic 后 UI 卡死无法恢复
**文件**: `src/main.rs:592-594`
**严重度**: P0 (UX dead-end)

`poll_job()` 中 `handle.join()` 返回 `Err(_)`（worker 线程 panic）时：
- 只设置 `self.error`，**不设置** `self.result`
- 导致第 900 行 `self.result.is_none() && self.error.is_none()` 同时隐藏 `action_buttons`
- 第 518 行 `self.result.is_some()` 为 false，`result_card`（含 Reset 按钮）也不显示
- 用户面前只剩错误卡片，无法任何操作，只能关闭重开

```rust
// main.rs:591-594
match handle.join() {
    Err(_) => {
        self.error = Some(self.t("error.thread_panic"));
        // BUG: self.result 未设置 → file_workflow 不显示任何按钮
    }
```

**修复**: `Err(_)` 分支增补 `self.result = Some(...)` 使 `result_card` 显示（带 Reset），或直接在 `file_workflow()` 中无论 error 状态都保留 Reset 按钮。

---

### BUG-02 — `error.thread_panic` 在所有 16 种语言中缺失
**文件**: `src/main.rs:594` + 16 个 `locales/*.json`
**严重度**: P0 (用户看到原始 key 字符串)

`error.thread_panic` 在全部 16 个 locale 文件中均不存在（包括 `en.json`）。`i18n.rs:145` 的 `lookup()` fallback: 目标语言 → 英语 → 原始 key。最后一步返回字符串 `"error.thread_panic"`，用户直接看到代码标识符。

```rust
// i18n.rs:138-146
fn lookup(lang: Language, key: &str) -> String {
    let store = locales();
    store.get(lang.code())
        .and_then(|dict| dict.get(key))
        .or_else(|| store.get("en").and_then(|dict| dict.get(key)))
        .cloned()
        .unwrap_or_else(|| key.to_string()) // ← 落在这一行
}
```

**修复**: 在 `en.json` 中添加 `"error.thread_panic": "Internal error — please restart"`，其他语言补齐。

---

### BUG-03 — 加密启用 + 不支持的格式 = 静默无反应
**文件**: `src/main.rs:1023-1025`
**严重度**: P0 (UX dead-end — 无声失败)

用户勾选加密后选择 .zst/.tar.gz/.tar.xz 等不支持加密的格式，点击 "Smart Compress" 时完全无响应。空的 `if` 块只有注释，没有任何 UI 反馈。

```rust
// main.rs:1023-1025
if self.crypto_enable && !self.encryption_format_ok() {
    // Don't set self.error — that hides all action buttons.
    // The error is shown inline in action_buttons().
    // ↑ 注释声称已实现，但 action_buttons() 中没有任何 inline error 代码
}
```

**修复**: 在该分支中添加一个可见的 warning（如临时修改按钮颜色 + tooltip，或在 `action_buttons` 上方显示一行红色提示文字）。不要设 `self.error`（会隐藏 buttons），使用本地标志变量控制 inline 显示。

---

## P1 — 健壮性问题

### BUG-04 — `glass.rs` 中 `expect("logo png")` 可 panic 整个应用
**文件**: `src/glass.rs:30`
**严重度**: P1 (崩溃风险)

```rust
pub fn load_logo_texture(ctx: &egui::Context, rage: bool) -> egui::TextureHandle {
    let rgba = image::load_from_memory(...)
        .expect("logo png")  // ← 若 PNG 数据损坏则 panic 整个进程
        .to_rgba8();
```

`include_bytes!` 在编译时嵌入，正常不会失败。但如果 build 过程出现问题或 PNG 文件被意外替换为损坏版本，整个应用直接崩溃，无任何恢复机会。

**修复**: 改用 `unwrap_or_else(|| { ... 纯色 fallback 纹理 ... })`，或至少改为 `unwrap_or_else(|| panic!("..."))` 给出更清晰的错误信息。

---

### BUG-05 — 14 种语言缺少 3 个翻译 key
**文件**: 14 个 `locales/*.json`（除 `en.json` 和 `zh.json`）
**严重度**: P1 (非英/中用户看到英文文本)

以下 3 个 key 在 `en.json`/`zh.json` 中存在，但在其他 14 种语言中缺失：

| Key | 使用位置 | fallback 效果 |
|-----|---------|--------------|
| `progress.encrypting_7z` | `bearcompress-core::compress.rs:284,345` | 7z 加密进度显示英文 |
| `error.disk_space_insufficient` | `bearcompress-core::disk.rs:76` | 磁盘不足错误显示英文 |
| `crypto.archive_password_hint` | `main.rs:1255` | 加密提示显示英文 |

缺失语言列表: de, es, fr, ja, kk, ko, lo, pt, ru, th, tr, uk, uz, vi

**修复**: 补齐 14 个 locale 文件的 3 个 key。可先机翻填充再人工校对。

---

### BUG-06 — `mpsc::channel()` 无界通道
**文件**: `src/main.rs:1750, 1822`
**严重度**: P1 (内存增长风险)

压缩/解压线程间使用 `mpsc::channel()`（无界），大量小文件快速产生进度消息时缓冲区无限增长。

```rust
// main.rs:1750
let (tx, rx) = mpsc::channel(); // ← 无界
// main.rs:1822
let (tx, rx) = mpsc::channel(); // ← 无界
```

**修复**: 改为 `mpsc::sync_channel(256)` 或在 `poll_job()` line 572-578 的 drain loop 中只保留最后一条（drain-and-keep-last pattern）。

---

## P2 — 可维护性问题

### BUG-07 — 0 tests
**范围**: 整个 `bearcompress-egui` crate
**严重度**: P2

`cargo test -p bearcompress-egui` 输出 `running 0 tests`。1926 行 GUI 代码零测试覆盖。

**修复**: 至少添加 headless egui state-machine 测试覆盖核心流程（analyze → compress → poll_job → result）。

---

### BUG-08 — `interpolate()` 索引替换脆断
**文件**: `src/i18n.rs:148-152`
**严重度**: P2 (定时炸弹)

```rust
fn interpolate(mut text: String, params: &[&str]) -> String {
    for (i, param) in params.iter().enumerate() {
        text = text.replace(&format!("{{{}}}", i), param);
        //       ↑ {1} 会误匹配 {10} 中的 {1}
    }
    text
}
```

当前参数最多 3 个，暂不触发。但如果未来有 ≥10 个参数的模板，`{1}` 替换会破坏 `{10}`。

**修复**: 使用全局 regex `Regex::new(&format!(r"\{{\{{{}\}}\}}", i))` 精确匹配。

---

### BUG-09 — 密码错误判断使用硬编码字符串比较
**文件**: `src/main.rs:603-604`
**严重度**: P2

```rust
if msg.key == "error.password_required"
    || msg.key == "error.password_wrong"
```

如果 `bearcompress-core` 改了这些 key 名称，这个分支静默失效 — 密码错误不再弹出 crypto modal。

**修复**: 在 `bearcompress-core` 中给 `I18nMessage` 添加语义化的 enum 标记（如 `I18nMessageKind::PasswordRequired`），或在 egui 侧定义常量。

---

### BUG-10 — 蒙古文字体已嵌入但无蒙古语支持
**文件**: `src/main.rs:54` + `src/i18n.rs:6-24`
**严重度**: P2 (i18n 缺口)

`NotoSansMongolian` 字体已通过 `include_bytes!` 嵌入（第 54 行），但：
- `Language` 枚举中没有 `Mn` 变体
- 没有 `locales/mn.json`
- 语言选择器中不显示蒙古语选项

**修复**: 添加 `Language::Mn` + `locales/mn.json` + 翻译。

---

## P3 — 代码气味

### BUG-11 — 错误状态下 `action_buttons` 被无条件隐藏
**文件**: `src/main.rs:900`
**严重度**: P3 (设计问题 — 与 BUG-01 相关但范围更广)

```rust
// file_workflow() 中
if let Some(err) = self.error.clone() {
    ui.add_space(12.0);
    self.error_card(ui, &err);  // error 显示在上方
}
if self.result.is_none() && self.error.is_none() {
    ui.add_space(12.0);
    self.action_buttons(ui, file);  // 然后 buttons 被隐藏
}
```

任何设置了 `self.error` 的场景都隐藏 action buttons，即使错误是可恢复的（如密码错误后的重试）。上一个 audit 的修复只加了 inline error 显示，但 buttons 隐藏逻辑未变。

---

## 修复优先级

| 序号 | Bug | 严重度 | 工作量 | 说明 |
|------|-----|--------|--------|------|
| 1 | BUG-03 加密格式静默无反应 | P0 | 极小 | 加 inline error 提示 |
| 2 | BUG-01 线程 panic 后 UI 卡死 | P0 | 小 | `Err(_)` 设 `result` |
| 3 | BUG-02 `error.thread_panic` 翻译缺失 | P0 | 极小 | en.json 加一行 |
| 4 | BUG-05 14 语言缺 3 keys | P1 | 中 | 批量补齐 locale |
| 5 | BUG-04 `expect("logo png")` crash | P1 | 小 | graceful fallback |
| 6 | BUG-06 无界通道 | P1 | 小 | sync_channel |
| 7 | BUG-10 蒙古语缺失 | P2 | 中 | 加 Language::Mn + mn.json |
| 8 | BUG-11 error 隐藏 buttons | P3 | 小 | 重构 file_workflow 条件 |
| 9 | BUG-08 interpolate 脆断 | P3 | 小 | regex 替换 |
| 10 | BUG-09 字符串比较 | P3 | 极小 | core 侧改 enum |
| 11 | BUG-07 0 tests | P3 | 大 | headless egui harness |
