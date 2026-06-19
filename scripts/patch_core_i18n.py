#!/usr/bin/env python3
"""One-off patch: replace Chinese msg()/report strings in compress.rs and decompress.rs."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "crates" / "bearcompress-core" / "src"

REPLACEMENTS = [
    ('use crate::error::{msg, Result};', 'use crate::error::{err, Result};\nuse crate::i18n_message::{i18n, i18n1, i18n2, i18n3, i18n6};'),
    ('msg(format!("源路径不存在: {}", source.display()))', 'err(i18n1("error.source_not_found", source.display().to_string()))'),
    ('msg(format!("无法创建输出目录: {}", e))', 'err(i18n1("error.output_dir_create", e.to_string()))'),
    ('msg(format!("无法创建输出目录: {}", e)))', 'err(i18n1("error.output_dir_create", e.to_string())))'),
    ('msg("操作已取消")', 'err(i18n("error.cancelled"))'),
    ('msg("无法识别的压缩格式")', 'err(i18n("error.archive_format_unknown"))'),
    ('msg(format!("尚未实现对 {} 格式的支持", archive_type))', 'err(i18n1("error.format_unsupported", archive_type.to_string()))'),
    ('msg(format!("7z 解压失败: {}", e))', 'err(i18n1("error.seven_z_decompress", e.to_string()))'),
    ('msg(format!("读取临时目录失败: {}", e))', 'err(i18n1("error.temp_dir_list", e.to_string()))'),
    ('msg(format!("读取条目失败: {}", e))', 'err(i18n1("error.temp_dir_entry", e.to_string()))'),
    ('msg(format!("移动文件失败: {}", e))', 'err(i18n1("error.move_failed", e.to_string()))'),
    ('msg(format!("无法打开文件: {}", e))', 'err(i18n1("error.file_open", e.to_string()))'),
    ('msg(format!("无效的 ZIP 文件: {}", e))', 'err(i18n1("error.zip_invalid", e.to_string()))'),
    ('msg(format!("ZIP 读取错误: {}", e))', 'err(i18n1("error.zip_read", e.to_string()))'),
    ('msg(format!("无法创建文件: {}", e))', 'err(i18n1("error.file_create", e.to_string()))'),
    ('msg(format!("写入文件失败: {}", e))', 'err(i18n1("error.file_write", e.to_string()))'),
    ('msg(format!("压缩炸弹防护: 解压后大小超过 {} GB", max_output / (1024*1024*1024)))', 'err(i18n1("error.zip_bomb", (max_output / (1024*1024*1024)).to_string()))'),
    ('msg(format!("ZSTD 解码器创建失败: {}", e))', 'err(i18n1("error.zstd_decoder", e.to_string()))'),
    ('msg(format!("无法读取 TAR 索引: {}", e))', 'err(i18n1("error.tar_index", e.to_string()))'),
    ('msg(format!("TAR 条目错误: {}", e))', 'err(i18n1("error.tar_entry", e.to_string()))'),
    ('msg(format!("路径错误: {}", e))', 'err(i18n1("error.path_invalid", e.to_string()))'),
    ('msg(format!("提取失败: {}", e))', 'err(i18n1("error.extract_failed", e.to_string()))'),
    ('msg(format!("GZIP 解压失败: {}", e))', 'err(i18n1("error.gzip_decompress", e.to_string()))'),
    ('msg(format!("ZSTD 解压失败: {}", e))', 'err(i18n1("error.zstd_decompress", e.to_string()))'),
    ('msg(format!("创建 7z 失败: {}", e))', 'err(i18n1("error.seven_z_create", e.to_string()))'),
    ('msg(format!("添加文件失败: {}", e))', 'err(i18n1("error.seven_z_add_file", e.to_string()))'),
    ('msg(format!("压缩失败: {}", e))', 'err(i18n1("error.compress_failed", e.to_string()))'),
    ('msg(format!("添加文件 {} 失败: {}", path.display(), e))', 'err(i18n2("error.seven_z_add_path", path.display().to_string(), e.to_string()))'),
    ('msg(e.to_string())', 'err(i18n1("error.compress_failed", e.to_string()))'),
    ('msg(format!("ZIP 错误: {}", e))', 'err(i18n1("error.zip", e.to_string()))'),
    ('msg(format!("拷贝数据失败: {}", e))', 'err(i18n1("error.copy_data", e.to_string()))'),
    ('msg(format!("ZIP 完成失败: {}", e))', 'err(i18n1("error.zip_finish", e.to_string()))'),
    ('msg(format!("TAR 添加文件失败: {}", e))', 'err(i18n1("error.tar_add_file", e.to_string()))'),
    ('msg(format!("TAR 添加目录失败: {}", e))', 'err(i18n1("error.tar_add_dir", e.to_string()))'),
    ('msg(format!("TAR.GZ 完成失败: {}", e))', 'err(i18n1("error.tar_gz_finish", e.to_string()))'),
    ('msg(format!("TAR.XZ 完成失败: {}", e))', 'err(i18n1("error.tar_xz_finish", e.to_string()))'),
    ('msg(format!("TAR 完成失败: {}", e))', 'err(i18n1("error.tar_finish", e.to_string()))'),
    ('msg(format!("无法获取源路径名: {}", source.display()))', 'err(i18n1("error.source_name", source.display().to_string()))'),
    ('msg(format!("创建临时 TAR 失败: {}", e))', 'err(i18n1("error.tar_create", e.to_string()))'),
    ('msg(format!("TAR 添加 {} 失败: {}", path.display(), e))', 'err(i18n2("error.tar_add_path", path.display().to_string(), e.to_string()))'),
    ('msg(format!("ZSTD 编码器创建失败: {}", e))', 'err(i18n1("error.zstd_encoder", e.to_string()))'),
    ('msg(format!("ZSTD 多线程配置失败: {}", e))', 'err(i18n1("error.zstd_mt", e.to_string()))'),
    ('msg(format!("ZSTD 结束失败: {}", e))', 'err(i18n1("error.zstd_finish", e.to_string()))'),
    ('msg(format!("读取失败: {}", e))', 'err(i18n1("error.read", e.to_string()))'),
    ('msg(format!("ZSTD 写入失败: {}", e))', 'err(i18n1("error.zstd_write", e.to_string()))'),
    ('report(progress, 100, 100, "完成", false)', 'report(progress, 100, 100, i18n("progress.done"), false)'),
    ('report(progress, 10, 100, "正在准备 7z 解压...", true)', 'report(progress, 10, 100, i18n("progress.preparing_7z_decompress"), true)'),
    ('report(progress, 1, 1, "7z 压缩完成", false)', 'report(progress, 1, 1, i18n("progress.seven_z_complete"), false)'),
    ('report(progress, 0, 100, "正在启动 TAR 压缩...", false)', 'report(progress, 0, 100, i18n("progress.starting_tar"), false)'),
    ('report(progress, 10, 100, "正在进行 GZIP 编码...", false)', 'report(progress, 10, 100, i18n("progress.gzip_encoding"), false)'),
    ('report(progress, 90, 100, "正在完成写入...", false)', 'report(progress, 90, 100, i18n("progress.finishing_write"), false)'),
    ('report(progress, 10, 100, "正在进行 XZ 编码...", false)', 'report(progress, 10, 100, i18n("progress.xz_encoding"), false)'),
    ('report(progress, 100, 100, "压缩完成", false)', 'report(progress, 100, 100, i18n("progress.compress_complete"), false)'),
    ('report(progress, 5, 100, "正在解压 TAR...", false)', 'report(progress, 5, 100, i18n("progress.decompressing_tar"), false)'),
    ('report(progress, 100, 100, "TAR 为空，解压完成", false)', 'report(progress, 100, 100, i18n("progress.tar_empty_complete"), false)'),
    ('report(progress, 100, 100, "GZIP 解压完成", false)', 'report(progress, 100, 100, i18n("progress.gzip_complete"), false)'),
    ('report(progress, pct.min(pct_end), 100, "正在 ZSTD 编码...", false)', 'report(progress, pct.min(pct_end), 100, i18n("progress.zstd_encoding"), false)'),
]

def patch_file(path: Path):
    text = path.read_text(encoding='utf-8')
    for old, new in REPLACEMENTS:
        text = text.replace(old, new)
    # report() signature
    text = text.replace(
        '    message: impl Into<String>,',
        '    message: crate::i18n_message::I18nMessage,',
    )
    # dynamic progress reports
    text = text.replace(
        'format!("正在添加 (7z): {}", path_display)',
        'i18n1("progress.adding_7z", path_display.to_string())',
    )
    text = text.replace(
        'format!("警告: 跳过 {} 个非普通文件（符号链接等）", skipped)',
        'i18n1("progress.skipped_symlinks", skipped.to_string())',
    )
    text = text.replace(
        'format!("正在添加 (ZIP): {}", name_str)',
        'i18n1("progress.adding_zip", name_str.to_string())',
    )
    text = text.replace(
        'format!("正在启动目录 ZSTD (level {}, {} 线程)...", level, strategy.threads)',
        'i18n2("progress.starting_dir_zstd", level.to_string(), strategy.threads.to_string())',
    )
    text = text.replace(
        'format!("正在多线程 ZSTD 压缩 ({} 线程)...", strategy.threads)',
        'i18n1("progress.multithread_zstd", strategy.threads.to_string())',
    )
    text = text.replace(
        'format!("正在打包 TAR: {}", rel)',
        'i18n1("progress.packaging_tar", rel.to_string())',
    )
    text = text.replace(
        'format!("正在提取 (ZIP): {}", short_name)',
        'i18n1("progress.extracting_zip", short_name.to_string())',
    )
    text = text.replace(
        'format!("正在提取: {}", name)',
        'i18n1("progress.extracting", name.to_string())',
    )
    text = text.replace(
        'format!("正在解压 GZIP: {}", out_name)',
        'i18n1("progress.decompressing_gzip", out_name.to_string())',
    )
    text = text.replace(
        'format!("正在解压 ZSTD: {}", out_name)',
        'i18n1("progress.decompressing_zstd", out_name.to_string())',
    )
    text = text.replace(
        'format!("ZSTD 解压完成: {} ({} 字节)", out_name, copied)',
        'i18n2("progress.zstd_complete", out_name.to_string(), copied.to_string())',
    )
    # path out of bounds errors - multiline
    text = text.replace(
        'return Err(msg(format!(\n                "解压产物越界: {} (基准: {})",\n                entry_path.display(),\n                base.display()\n            )));',
        'return Err(err(i18n2(\n                "error.path_out_of_bounds",\n                entry_path.display().to_string(),\n                base.display().to_string(),\n            )));',
    )
    text = text.replace(
        'return Err(msg(format!(\n                "拒绝越界路径: {} (基准: {})",\n                outpath.display(),\n                dest_base.display()\n            )));',
        'return Err(err(i18n2(\n                "error.path_rejected",\n                outpath.display().to_string(),\n                dest_base.display().to_string(),\n            )));',
    )
    text = text.replace(
        'return Err(msg(format!(\n                "拒绝越界路径: {} (基准: {})",\n                outpath.display(),\n                output.display()\n            )));',
        'return Err(err(i18n2(\n                "error.path_rejected",\n                outpath.display().to_string(),\n                output.display().to_string(),\n            )));',
    )
    path.write_text(text, encoding='utf-8')
    print(f"Patched {path.name}")

for name in ("compress.rs", "decompress.rs"):
    patch_file(ROOT / name)
