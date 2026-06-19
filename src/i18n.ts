export type Language = "zh" | "en";

export const translations = {
    zh: {
        "app.title": "BearCompress",
        "app.subtitle": "智能检测 · 自动优化 · 极致压缩",
        "drop.text": "拖拽文件或文件夹到此处",
        "drop.subtext": "或者点击下方按钮选择",
        "btn.select_file": "选择文件",
        "btn.select_folder": "选择文件夹",
        "btn.compress": "智能压缩",
        "btn.decompress": "智能解压",
        "btn.reset": "继续处理其他文件",
        "info.path": "路径",
        "info.size": "大小",
        "info.count": "文件数量",
        "info.type": "类型",
        "info.cpu_cores": "CPU核心",
        "info.cpu_usage": "CPU使用率",
        "info.memory": "可用内存",
        "info.strategy": "AI 建议策略",
        "info.default_format_label": "默认格式",
        "hw.monitor_failed": "硬件监控已停止更新",
        "status.preparing": "准备中...",
        "status.analyzing": "正在分析...",
        "status.compressing": "正在压缩...",
        "status.decompressing": "正在解压...",
        "status.completed": "操作完成",
        "status.analysis_success": "分析完成: {0}",
        "result.compress_success": "压缩结束",
        "result.decompress_success": "解压结束",
        "settings.title": "应用设置",
        "settings.language": "界面语言",
        "settings.default_format": "默认压缩格式",
        "settings.updates": "检查更新",
        "settings.auto_update": "自动检查更新",
        "settings.shell": "系统集成",
        "settings.context_menu": "注册右键菜单",
        "settings.context_menu_remove": "取消右键菜单",
        "settings.file_assoc": "注册文件关联",
        "settings.file_assoc_remove": "取消文件关联",
        "settings.shell_remove_all": "取消全部系统集成",
        "settings.save": "保存并关闭",
        "settings.success": "设置已保存",
        "settings.unregister_success": "已取消注册",
        "error.analyze": "分析失败",
        "error.generic": "操作失败",
        "error.clipboard_failed": "无法复制到剪贴板",
        "common.error": "错误",
        "common.cancel": "取消",
        "common.retry": "重试",
        "type.file": "文件",
        "type.folder": "文件夹",
        "type.archive": "压缩文件",
        "strategy.compress": "建议使用{0}压缩，{1}线程，{2}",
        "strategy.decompress": "{0}线程解压，{1}",
        "level.fastest": "最快",
        "level.fast": "快速",
        "level.normal": "标准",
        "level.maximum": "高",
        "level.ultra": "超高",
        "tier.auto": "自动",
        "tier.fast": "极速",
        "tier.normal": "正常",
        "tier.extreme": "极限",
        "settings.compression_tier": "压缩档位",
        "settings.tier_auto": "自动（根据负载）",
        "settings.tier_fast": "极速",
        "settings.tier_normal": "正常",
        "settings.tier_extreme": "极限",
        "info.cpu_cores_logical": "{0} 逻辑核",
        "result.open_folder": "打开文件夹",
        "result.copy_path": "复制路径",
        "result.path_copied": "路径已复制",
        "btn.cancel": "取消",
        "btn.pause": "暂停",
        "btn.resume": "继续",
        "status.paused": "已暂停，点击继续…",
        "settings.cancel": "取消",
        "strategy.desc.high_load": "系统负载较高，启用智能避让模式",
        "strategy.desc.low_memory": "内存资源紧张，使用轻量模式",
        "strategy.desc.small_file": "小文件快速处理",
        "strategy.desc.multi_thread": "标准并发压缩",
        "strategy.desc.ultra": "资源充足，开启效率模式",
        "strategy.desc.balance": "平衡模式",
        "strategy.desc.big_file": "大文件处理模式",
        "strategy.desc.fast_decompress": "快速解压模式"
    },
    en: {
        "app.title": "BearCompress",
        "app.subtitle": "Smart Detect · Auto Optimize · Ultra Compress",
        "drop.text": "Drag files or folders here",
        "drop.subtext": "Or click buttons below",
        "btn.select_file": "Select File",
        "btn.select_folder": "Select Folder",
        "btn.compress": "Smart Compress",
        "btn.decompress": "Smart Decompress",
        "btn.reset": "Process more files",
        "info.path": "Path",
        "info.size": "Size",
        "info.count": "Files",
        "info.type": "Type",
        "info.cpu_cores": "CPU Cores",
        "info.cpu_usage": "CPU Load",
        "info.memory": "Free RAM",
        "info.strategy": "AI Strategy",
        "info.default_format_label": "Default Format",
        "hw.monitor_failed": "Hardware monitor stopped",
        "status.preparing": "Preparing...",
        "status.analyzing": "Analyzing...",
        "status.compressing": "Compressing...",
        "status.decompressing": "Decompressing...",
        "status.completed": "Completed",
        "status.analysis_success": "Analysis completed: {0}",
        "result.compress_success": "Compression finished",
        "result.decompress_success": "Decompression finished",
        "settings.title": "Settings",
        "settings.language": "Language",
        "settings.default_format": "Default Format",
        "settings.updates": "Check Updates",
        "settings.auto_update": "Auto Check",
        "settings.shell": "System Integration",
        "settings.context_menu": "Context Menu",
        "settings.context_menu_remove": "Remove Context Menu",
        "settings.file_assoc": "File Associations",
        "settings.file_assoc_remove": "Remove File Associations",
        "settings.shell_remove_all": "Remove All Integration",
        "settings.save": "Save & Close",
        "settings.success": "Settings saved",
        "settings.unregister_success": "Unregistered successfully",
        "error.analyze": "Analysis failed",
        "error.generic": "Operation failed",
        "error.clipboard_failed": "Failed to copy to clipboard",
        "common.error": "Error",
        "common.cancel": "Cancel",
        "common.retry": "Retry",
        "type.file": "File",
        "type.folder": "Folder",
        "type.archive": "Archive",
        "strategy.compress": "Recommend {0} compression, {1} threads, {2}",
        "strategy.decompress": "{0} threads decompress, {1}",
        "level.fastest": "Fastest",
        "level.fast": "Fast",
        "level.normal": "Normal",
        "level.maximum": "Maximum",
        "level.ultra": "Ultra",
        "tier.auto": "Auto",
        "tier.fast": "Fast",
        "tier.normal": "Normal",
        "tier.extreme": "Extreme",
        "settings.compression_tier": "Compression Tier",
        "settings.tier_auto": "Auto (load-aware)",
        "settings.tier_fast": "Fast",
        "settings.tier_normal": "Normal",
        "settings.tier_extreme": "Extreme",
        "info.cpu_cores_logical": "{0} logical cores",
        "result.open_folder": "Open Folder",
        "result.copy_path": "Copy Path",
        "result.path_copied": "Path copied",
        "btn.cancel": "Cancel",
        "btn.pause": "Pause",
        "btn.resume": "Resume",
        "status.paused": "Paused — click Resume…",
        "settings.cancel": "Cancel",
        "strategy.desc.high_load": "High system load, smart evasion mode",
        "strategy.desc.low_memory": "Low memory, lightweight mode",
        "strategy.desc.small_file": "Fast processing for small files",
        "strategy.desc.multi_thread": "Standard concurrent compression",
        "strategy.desc.ultra": "Sufficient resources, high-efficiency mode",
        "strategy.desc.balance": "Balanced mode",
        "strategy.desc.big_file": "Big file processing",
        "strategy.desc.fast_decompress": "Fast decompression mode"
    }
};

let currentLang: Language = (localStorage.getItem("language") as Language) || "zh";

export function getLanguage(): Language {
    return currentLang;
}

export function setLanguage(lang: Language) {
    currentLang = lang;
    localStorage.setItem("language", lang);
}

export function t(key: string, params?: string[]): string {
    const dict = translations[currentLang] || translations.zh;
    // 缺失 key 时返回空字符串，避免显示原始 key 给用户看
    let text = (dict as any)[key];
    if (typeof text !== "string") {
        text = "";
    }

    if (params && params.length > 0) {
        params.forEach((p, i) => {
            // 尝试翻译参数本身（如果它是 key）
            const translatedParam = (dict as any)[p] || p;
            // 使用全局正则替换，避免 {0} 出现两次时只替换第一个
            // 也避免 {1} 误匹配 {11}（用 \b 风格——但 JS 正则不支持 lookbehind，我们用倒序遍历规避）
            text = text.replace(new RegExp(`\\{${i}\\}`, "g"), translatedParam);
        });
    }

    return text;
}
