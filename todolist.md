# BearCompress Todo List

> 更新日期: 2026-06-19  
> 来源: 历次代码审查（历史 18 条见 `bug.md` 备份）+ `bug.md`（本轮新发现 21 条）+ 产品/架构需求（ZSTD 核心、三档策略、core 库、无感压缩、备份场景）

---

## bug.md 核实结论

| 编号 | 结论 | 说明 |
|------|------|------|
| SEC-01 | ✅ 属实 | `is_path_safe` 在 `canonicalize` 失败时用含 `../` 的路径做 `starts_with`，可被绕过 |
| SEC-02 | ✅ 属实 | 7z 先 `decompress_file` 落地，再 `validate_no_zip_slip`（TOCTOU） |
| BUG-01 | ✅ 属实 | `collect_entries` 用 `par_bridge`，条目顺序不确定 |
| BUG-02 | ✅ 属实 | 空 TAR 时 `total=0` 进度计算无意义 |
| BUG-03 | ✅ 属实 | 无 HT 的 CPU 会把 E-core 估成 0 |
| BUG-04 | ✅ 属实 | `.gz` / `.zst` 解压用 `File::create` 静默覆盖 |
| BUG-05 | ⚠️ 部分属实 | 失败时 `showError(response.message)` 已展示原文；缺 `message_key` / 统一 i18n |
| BUG-06 | ✅ 属实 | 后缀列表缺 `.zstd`，且 `.zst` 会先匹配 `archive.zstd` → 错误剥离为 `archive.z` |
| BUG-07 | ✅ 属实 | ZIP 压缩读文件无 `BufReader`（其它路径用 1MB 缓冲） |
| BUG-08 | ✅ 属实 | 硬件监控 `setInterval` 未保存句柄、未清理 |
| QUAL-01 | ✅ 属实 | `tier.fast/normal/extreme` 未写入 `i18n.ts` |
| QUAL-02 | ✅ 属实 | `TierPreference::from_str` 无效输入静默回退 Auto |
| QUAL-03 | ✅ 属实 | 7z 目录压缩跳过非普通文件（符号链接等）无提示 |
| PERF-01 | ⚠️ 部分属实 | `par_bridge` 对 WalkDir 未必更快，需实测；顺序问题见 BUG-01 |
| PERF-02 | ⚠️ 部分属实 | 已传 `analysis` 避免二次 `analyze_path`，但 `collect_entries` 仍会再遍历目录 |
| PERF-03 | ✅ 属实 | 解压结束后 `count_files` 全量再扫一遍 |
| PERF-04 | ✅ 属实 | TAR 解压 `entries().collect()` 全量进内存 |
| PERF-05 | ✅ 属实 | 目录 ZSTD 瓶颈在单线程 TAR，多线程 ZSTD 收益有限（设计认知，非必改） |

---

## P0 — 安全与数据完整性

- [ ] **SEC-01** 重写路径安全校验：用 `Path::components` 规范化拼接，禁止 `..`；禁止依赖未创建路径的 `canonicalize` 回退
- [ ] **SEC-02** 7z 解压改为临时目录 → 校验 → `rename`；失败时清理临时目录
- [ ] **SEC-01 扩展** ZIP/TAR 解压统一同一套 `resolve_safe_child_path(output_base, relative)`，移除 `canonical == outpath` 绕过分支
- [ ] **BUG-04** 单文件 `.gz` / `.zst` 解压：存在则自动编号或 `create_new` + 提示，与目录 `next_unique_dir` 策略一致
- [ ] **取消压缩时删除半成品**（与 SEC 联动）：协作式 `CancelToken`，取消后删未完成输出文件

---

## P1 — 核心体验与产品定位

### ZSTD 为核心

- [ ] 设置页默认格式 `.tar.zst` 置顶，文档说明：单文件 → `.zst`，目录 → `.tar.zst`
- [ ] 文件关联 / 右键注册增加 `.zst`、`.tar.zst`（`win_registry.rs`）
- [ ] 解压端大 `.tar.zst` 流式处理与进度细化（减少长时间卡在 10%/90%）

### 三档压缩策略（极速 / 正常 / 极限）

- [ ] **QUAL-01** `i18n.ts` 补充 `tier.fast` / `tier.normal` / `tier.extreme` / `tier.auto`
- [ ] 设置页增加「压缩档位」选择（auto / fast / normal / extreme），读写 `localStorage compression-tier`
- [ ] 分析失败响应补充 `message_key: "error.analyze"`（**BUG-05**）
- [ ] **BUG-03** P/E 核估算：UI 标注「估算」或结合 CPU 型号字符串改进启发式

### 无感压缩（差异化）

- [ ] **协作式取消**：`bearcompress-core` 增加 `CancelToken`，循环内检查；Tauri 命令 `cancel_compress`
- [ ] **协作式暂停**（文件边界）：暂停在下一文件前阻塞，单文件 ZSTD 仅支持取消
- [ ] 压缩任务可关窗口、托盘/任务栏看进度（可选后续）
- [ ] 保持 `PriorityGuard`（`BELOW_NORMAL`），文档化「无感压缩」卖点

### bearcompress-core 库（备份场景）

- [ ] `CompressRequest` 支持传入预收集的 `entry_paths`，消除压缩时第二次 WalkDir（**PERF-02**）
- [ ] 备份 demo crate 或 `examples/backup_snapshot.rs`：扫描 → 策略 → ZSTD 打包 → 进度回调
- [ ] 文档：`crates/bearcompress-core` README（依赖方式、API 示例）

---

## P2 — Bug 修复与性能

- [ ] **BUG-01** `collect_entries` 顺序收集；仅 metadata/统计阶段用 `par_iter`
- [ ] **PERF-01** 评估 `analyze_path`：顺序 WalkDir + 并行 metadata，移除 IO 路径上的 `par_bridge`
- [ ] **BUG-07** ZIP 压缩读文件改为 `BufReader::with_capacity(1MB, ...)`
- [ ] **PERF-03** 解压过程中累积 `file_count` / `total_size`，去掉事后 `count_files`（或改为可选）
- [ ] **PERF-04** TAR 解压改为流式 `entries()` 迭代，不 `collect()`
- [ ] **BUG-06** `path.rs` 后缀列表加入 `.zstd`，且长后缀优先于 `.zst`
- [ ] **BUG-02** 空 TAR 进度直接报 100%
- [ ] **QUAL-03** 7z 压缩跳过 symlink/junction 时打日志或进度警告
- [ ] **QUAL-02** 无效 `compression_tier` 返回错误或前端校验

---

## P3 — UI / 工程债

- [ ] **BUG-08** 保存 `hwTimer`，`beforeunload` / 页面隐藏时 `clearInterval`；压缩进行中可降低轮询频率
- [ ] 分析阶段显示「正在分析…」（`status.analyzing` 已定义未用）
- [ ] 结果页：「打开文件夹」「复制路径」
- [ ] 设置弹窗：Esc / 遮罩关闭、取消按钮；移除或实现「检查更新」「自动更新」占位
- [ ] 补充 `logo.png` 或改用 SVG，修复首页破损图
- [ ] `index.html` 去重 `styles.css` 引用
- [ ] 页脚年份、路径区域可选中复制（`user-select` 局部放开）
- [ ] `progress-message` 元素与 `progress-status` 职责统一

---

## P4 — 可选 / 长期

- [ ] 7z 压缩接入 `CompressionStrategy`（级别/线程，受 `sevenz-rust` API 限制）
- [ ] **PERF-05** 目录 ZSTD：评估并行 TAR 分块或先打包临时 tar 再流式 zstd
- [ ] 基准脚本：同数据集 zip vs tar.zst 耗时/体积对比（支撑营销）
- [ ] 增量备份语义：快照 ID、校验和、保留策略（备份产品层，依赖 core 库）

---

## 明确不做 / 已澄清

- **不必为压缩引入 Axum**：桌面端用 Tauri + `spawn_blocking` 即可；Axum 仅在未来「HTTP Agent」场景考虑
- **不必在 core 库绑 Tokio**：取消/暂停用 `AtomicBool` / `CancelToken` + 协作式检查
- **PERF-05** 目录 ZSTD 多线程收益有限：记录为设计权衡，非缺陷

---

## 建议实施顺序

1. P0 安全（SEC-01/02 + 取消删半成品）  
2. P1 档位 UI + i18n + 取消/暂停基础设施  
3. P2 性能（去双遍扫描、TAR 流式、ZIP BufReader）  
4. P3 UI 打磨  
5. P4 备份 demo 与对外叙事  

---

## 参考定位（竞争优势）

- **无感**：低优先级 + 负载高时自动极速档  
- **ZSTD 默认**：速度/体积/开源格式  
- **可嵌入**：`bearcompress-core` 给备份软件当压缩层，而非只做又一个 7-Zip 窗口  
