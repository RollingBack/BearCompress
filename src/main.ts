import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { t, getLanguage, setLanguage, Language } from "./i18n";

// 禁止右键菜单 - 顶层全局拦截
document.addEventListener("contextmenu", (e) => {
  e.preventDefault();
}, { capture: true });

console.log("BearCompress script 开始加载");

// 状态管理
let currentPath: string | null = null;

// DOM元素
let dropZone: HTMLElement | null = null;
let btnSelectFile: HTMLButtonElement | null = null;
let btnSelectFolder: HTMLButtonElement | null = null;
let fileInfo: HTMLElement | null = null;
let filePath: HTMLElement | null = null;
let fileSize: HTMLElement | null = null;
let fileCount: HTMLElement | null = null;
let fileType: HTMLElement | null = null;
let cpuCores: HTMLElement | null = null;
let cpuUsage: HTMLElement | null = null;
let availableMemory: HTMLElement | null = null;
let strategyText: HTMLElement | null = null;
let btnCompress: HTMLButtonElement | null = null;
let btnDecompress: HTMLButtonElement | null = null;
let progressContainer: HTMLElement | null = null;
let progressTitle: HTMLElement | null = null;
let progressStatus: HTMLElement | null = null;
let progressFill: HTMLElement | null = null;
let resultContainer: HTMLElement | null = null;
let resultContent: HTMLElement | null = null;
let resultTitle: HTMLElement | null = null;
let btnReset: HTMLButtonElement | null = null;
let settingsModal: HTMLElement | null = null;
let btnCloseSettings: HTMLButtonElement | null = null;
let titlebarSettings: HTMLElement | null = null;
let formatChip: HTMLElement | null = null;
let formatChipValue: HTMLElement | null = null;
let hwStripCores: HTMLElement | null = null;
let hwStripUsage: HTMLElement | null = null;
let hwStripMem: HTMLElement | null = null;

const appWindow = getCurrentWindow();

// 初始化应用
function initApp() {
  console.log("初始化应用...");

  // 获取DOM元素
  dropZone = document.getElementById("drop-zone") as HTMLElement;
  btnSelectFile = document.getElementById("btn-select-file") as HTMLButtonElement;
  btnSelectFolder = document.getElementById("btn-select-folder") as HTMLButtonElement;
  fileInfo = document.getElementById("file-info") as HTMLElement;
  filePath = document.getElementById("file-path") as HTMLElement;
  fileSize = document.getElementById("file-size") as HTMLElement;
  fileCount = document.getElementById("file-count") as HTMLElement;
  fileType = document.getElementById("file-type") as HTMLElement;
  cpuCores = document.getElementById("cpu-cores") as HTMLElement;
  cpuUsage = document.getElementById("cpu-usage") as HTMLElement;
  availableMemory = document.getElementById("available-memory") as HTMLElement;
  strategyText = document.getElementById("strategy-text") as HTMLElement;
  btnCompress = document.getElementById("btn-compress") as HTMLButtonElement;
  btnDecompress = document.getElementById("btn-decompress") as HTMLButtonElement;
  progressContainer = document.getElementById("progress-container") as HTMLElement;
  progressTitle = document.getElementById("progress-title") as HTMLElement;
  progressStatus = document.getElementById("progress-status") as HTMLElement;
  progressFill = document.getElementById("progress-fill") as HTMLElement;
  resultContainer = document.getElementById("result-container") as HTMLElement;
  resultContent = document.getElementById("result-content") as HTMLElement;
  resultTitle = document.getElementById("result-title") as HTMLElement;
  btnReset = document.getElementById("btn-reset") as HTMLButtonElement;
  settingsModal = document.getElementById("settings-modal") as HTMLElement;
  btnCloseSettings = document.getElementById("btn-close-settings") as HTMLButtonElement;
  titlebarSettings = document.getElementById("titlebar-settings") as HTMLElement;
  formatChip = document.getElementById("format-chip") as HTMLElement;
  formatChipValue = document.getElementById("format-chip-value") as HTMLElement;
  hwStripCores = document.getElementById("hw-strip-cores") as HTMLElement;
  hwStripUsage = document.getElementById("hw-strip-usage") as HTMLElement;
  hwStripMem = document.getElementById("hw-strip-mem") as HTMLElement;

  // 标题栏按钮 - 优先绑定
  const minBtn = document.getElementById("titlebar-minimize");
  const closeBtn = document.getElementById("titlebar-close");

  if (minBtn) {
    minBtn.onclick = () => appWindow.minimize();
  }
  if (closeBtn) {
    closeBtn.onclick = () => appWindow.close();
  }

  // 检查关键元素
  if (!dropZone || !btnSelectFile || !btnSelectFolder || !btnCompress || !btnDecompress) {
    console.error("关键DOM元素未找到！");
    return;
  }

  console.log("DOM元素获取成功，开始绑定事件...");

  // 选择文件按钮
  btnSelectFile.addEventListener("click", async () => {
    try {
      const selected = await open({
        multiple: false,
        filters: [],
      });
      if (selected && typeof selected === "string") {
        handleFileSelect(selected);
      }
    } catch (error) {
      showError(`选择文件失败: ${error}`);
    }
  });

  // 选择文件夹按钮
  btnSelectFolder.addEventListener("click", async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
      });
      if (selected && typeof selected === "string") {
        handleFileSelect(selected);
      }
    } catch (error) {
      showError(`选择文件夹失败: ${error}`);
    }
  });

  // 压缩按钮
  btnCompress.addEventListener("click", async () => {
    if (!currentPath) return;
    if (btnCompress) btnCompress.disabled = true;
    if (btnDecompress) btnDecompress.disabled = true;
    try {
      if (fileInfo) fileInfo.style.display = "none";
      showProgress(t("status.compressing"), t("status.preparing"), 10);
      const defaultFormat = localStorage.getItem("default-format") || "7z";
      // 不要用 setTimeout 提前跳转：等待 invoke 真正返回（说明后端解压/压缩完成）
      // 再让前端展示结果。中间的进度通过后端 emit "progress" 事件持续推送。
      const result = await invoke<string>("compress_files", {
        request: {
          source_path: currentPath,
          output_path: null,
          format: defaultFormat
        }
      });
      showProgress(t("status.completed"), t("status.completed"), 100, false, false);
      showResult(t("result.compress_success"), result, true);
    } catch (error) {
      showError(String(error));
    } finally {
      if (btnCompress) btnCompress.disabled = false;
      if (btnDecompress) btnDecompress.disabled = false;
    }
  });

  // 解压按钮
  btnDecompress.addEventListener("click", async () => {
    if (!currentPath) return;
    if (btnCompress) btnCompress.disabled = true;
    if (btnDecompress) btnDecompress.disabled = true;
    try {
      if (fileInfo) fileInfo.style.display = "none";
      showProgress(t("status.decompressing"), t("status.preparing"), 10);
      // 等待 invoke 真正完成，不要 setTimeout 提前跳转到结果页
      const result = await invoke<string>("decompress_files", {
        request: { source_path: currentPath, output_path: null }
      });
      showProgress(t("status.completed"), t("status.completed"), 100, false, false);
      showResult(t("result.decompress_success"), result, true);
    } catch (error) {
      showError(String(error));
    } finally {
      if (btnCompress) btnCompress.disabled = false;
      if (btnDecompress) btnDecompress.disabled = false;
    }
  });

  // 重置按钮
  btnReset?.addEventListener("click", resetUI);

  // 监听后端进度事件
  listen("progress", (event: any) => {
    const payload = event.payload;
    showProgress(
      progressTitle?.textContent || t("status.processing"),
      payload.message,
      payload.percentage,
      false, // isError
      payload.is_indeterminate
    );
  });

  appWindow.onDragDropEvent((event) => {
    if (event.payload.type === "enter" || event.payload.type === "over") {
      if (dropZone) dropZone.classList.add("dragover");
    } else if (event.payload.type === "drop") {
      if (dropZone) dropZone.classList.remove("dragover");
      const paths = event.payload.paths;
      if (paths.length > 0) handleFileSelect(paths[0]);
    } else if (event.payload.type === "leave") {
      if (dropZone) dropZone.classList.remove("dragover");
    }
  });

  // 设置按钮
  titlebarSettings?.addEventListener("click", () => {
    settingsModal?.classList.add("active");
    // 加载当前设置
    const langSelect = document.getElementById("setting-language") as HTMLSelectElement;
    if (langSelect) langSelect.value = getLanguage();

    const autoUpdate = document.getElementById("setting-auto-update") as HTMLInputElement;
    if (autoUpdate) autoUpdate.checked = localStorage.getItem("auto-update") === "true";

    const formatSelect = document.getElementById("setting-default-format") as HTMLSelectElement;
    if (formatSelect) formatSelect.value = localStorage.getItem("default-format") || "7z";
  });

  // 关闭设置
  btnCloseSettings?.addEventListener("click", () => {
    const langSelect = document.getElementById("setting-language") as HTMLSelectElement;
    if (langSelect) {
      const newLang = langSelect.value as Language;
      if (newLang !== getLanguage()) {
        setLanguage(newLang);
        updateUIText();
      }
    }

    const autoUpdate = document.getElementById("setting-auto-update") as HTMLInputElement;
    if (autoUpdate) localStorage.setItem("auto-update", String(autoUpdate.checked));

    const formatSelect = document.getElementById("setting-default-format") as HTMLSelectElement;
    if (formatSelect) {
      localStorage.setItem("default-format", formatSelect.value);
      refreshFormatChip(); // 同步更新首页格式标识
    }

    settingsModal?.classList.remove("active");
  });

  // 注册功能 (占位)
  document.getElementById("btn-register-menu")?.addEventListener("click", async () => {
    try {
      await invoke("register_context_menu");
      alert(t("settings.success"));
    } catch (e) { showError(String(e)); }
  });

  document.getElementById("btn-register-assoc")?.addEventListener("click", async () => {
    try {
      await invoke("register_file_associations");
      alert(t("settings.success"));
    } catch (e) { showError(String(e)); }
  });

  // 初始化格式标识 (BUG-08 修复)
  refreshFormatChip();
  formatChip?.addEventListener("click", () => {
    settingsModal?.classList.add("active");
    const formatSelect = document.getElementById("setting-default-format") as HTMLSelectElement;
    if (formatSelect) formatSelect.value = localStorage.getItem("default-format") || "7z";
  });

  updateUIText();

  // 启动实时硬件监控
  startHardwareMonitoring();

  // 处理启动参数 (如果从右键或关联打开)
  checkInitialPath();

  // 监听新实例启动（多开拦截并传递路径）
  listen("new-instance-path", (event) => {
    const path = event.payload as string;
    if (path) {
      handleFileSelect(path);
      // 确保窗口可见并置顶
      appWindow.unminimize();
      appWindow.setFocus();
    }
  });

  console.log("事件绑定完成");
}

function startHardwareMonitoring() {
  // 每 2 秒更新一次硬件信息 - 始终运行（包括首页），让用户随时能看到系统状态
  let consecutiveFailures = 0;
  const FAILURE_THRESHOLD = 5;
  setInterval(async () => {
    try {
      const stats = await invoke<any>("get_hardware_info");
      updateHardwareDisplay(stats);
      consecutiveFailures = 0;
      const strip = document.getElementById("hw-strip");
      if (strip) strip.classList.remove("hw-strip-error");
    } catch (e) {
      console.error("Hardware monitor error:", e);
      consecutiveFailures += 1;
      if (consecutiveFailures >= FAILURE_THRESHOLD) {
        const strip = document.getElementById("hw-strip");
        if (strip) {
          strip.classList.add("hw-strip-error");
          strip.title = t("hw.monitor_failed") || "硬件监控已停止更新";
        }
      }
    }
  }, 2000);
}

function updateHardwareDisplay(data: any) {
  const coresStr = data.cpu_cores.toString();
  const usageStr = `${data.cpu_usage.toFixed(1)}%`;
  const memStr = `${data.available_memory_gb.toFixed(2)} GB`;

  // 文件信息卡片里的硬件区
  if (cpuCores) cpuCores.textContent = coresStr;
  if (cpuUsage) cpuUsage.textContent = usageStr;
  if (availableMemory) availableMemory.textContent = memStr;

  // 首页实时硬件指示条
  if (hwStripCores) hwStripCores.textContent = coresStr;
  if (hwStripUsage) hwStripUsage.textContent = usageStr;
  if (hwStripMem) hwStripMem.textContent = memStr;
}

function refreshFormatChip() {
  if (!formatChipValue) return;
  const fmt = localStorage.getItem("default-format") || "7z";
  formatChipValue.textContent = fmt.startsWith(".") ? fmt : `.${fmt}`;
}

async function checkInitialPath() {
  try {
    const path = await invoke<string | null>("get_initial_path");
    if (path) {
      handleFileSelect(path);
    }
  } catch (e) {
    console.error("Failed to get initial path:", e);
  }
}

function updateUIText() {
  document.querySelectorAll("[data-i18n]").forEach(el => {
    const key = el.getAttribute("data-i18n");
    if (key) {
      // 特殊处理含有 HTML 结构的元素，或者直接更新 textContent
      const translation = t(key);
      if (el.children.length === 0) {
        el.textContent = translation;
      } else {
        // 如果有子元素（如图标），尝试寻找文本节点进行替换
        const textNode = Array.from(el.childNodes).find(node => node.nodeType === Node.TEXT_NODE);
        if (textNode) {
          textNode.textContent = translation;
        }
      }
    }
  });

  // 更新占位符或其他非文本内容
  // (drop.text 已通过 [data-i18n="drop.text"] 属性由上面循环处理，无需额外手动更新)
}

// 处理文件选择
async function handleFileSelect(path: string) {
  try {
    showLoading();
    const response = await invoke<any>("analyze_path", { path: path });
    if (response.success) {
      currentPath = path;
      displayFileInfo(response);
      if (dropZone) dropZone.style.display = "none";
      const dzButtons = document.querySelector(".drop-zone-buttons") as HTMLElement;
      if (dzButtons) dzButtons.style.display = "none";
      if (fileInfo) fileInfo.style.display = "block";

      // 更新标题消息（如果是 I18n 键）
      if (response.message_key) {
        console.log("Analysis Success:", t(response.message_key, response.message_params));
      }
    } else {
      showError(response.message);
    }
  } catch (error) {
    showError(`${t("error.analyze")}: ${error}`);
  }
}

// 显示文件信息
function displayFileInfo(data: any) {
  if (!filePath || !fileSize || !fileCount || !fileType || !cpuCores || !cpuUsage || !availableMemory || !strategyText || !btnCompress || !btnDecompress) return;

  filePath.textContent = data.file_info.path;
  fileSize.textContent = data.file_info.formatted_size;
  fileCount.textContent = data.file_info.file_count.toString();

  // 翻译类型
  if (data.file_info.is_archive) {
    const archName = data.file_info.archive_type ? data.file_info.archive_type.toUpperCase() : "";
    fileType.textContent = archName ? `${archName} ${t("type.archive")}` : t("type.archive");
  } else {
    fileType.textContent = data.file_info.is_single_file ? t("type.file") : t("type.folder");
  }

  // 更新硬件信息
  updateHardwareDisplay(data.hardware_info);

  // 使用 I18n 渲染策略（始终走 i18n，缺失 key 时 t() 返回空串以避免显示原始 key）
  if (data.strategy_report.action_key) {
    const translated = t(data.strategy_report.action_key, data.strategy_report.action_params);
    strategyText.textContent = translated || t("info.strategy") || "AI 建议策略";
  } else {
    strategyText.textContent = t("info.strategy") || "AI 建议策略";
  }

  // 更新按钮状态和样式
  if (data.file_info.is_archive) {
    btnDecompress.disabled = false;
    btnCompress.disabled = true;
    btnDecompress.classList.add("btn-primary");
    btnDecompress.classList.remove("btn-secondary");
    btnCompress.classList.add("btn-secondary");
    btnCompress.classList.remove("btn-primary");
  } else {
    btnCompress.disabled = false;
    btnDecompress.disabled = true;
    btnCompress.classList.add("btn-primary");
    btnCompress.classList.remove("btn-secondary");
    btnDecompress.classList.add("btn-secondary");
    btnDecompress.classList.remove("btn-primary");
  }
}

function showLoading() {
  if (progressContainer) progressContainer.style.display = "none";
  if (resultContainer) resultContainer.style.display = "none";
}

function showError(message: string) {
  console.error("Operation Error:", message);
  const errTitle = t("common.error");
  showProgress(errTitle || "错误", message, 0, true);
  if (resultTitle) resultTitle.textContent = errTitle || "操作失败";
  if (resultContent) resultContent.textContent = message;

  // 保持错误状态可见
  if (progressContainer) progressContainer.style.display = "block";
  if (resultContainer) resultContainer.style.display = "block";
  if (fileInfo) fileInfo.style.display = "none";
  if (dropZone) dropZone.style.display = "none";
}

function showProgress(title: string, status: string, percent: number, isError: boolean = false, isIndeterminate: boolean = false) {
  if (!progressTitle || !progressStatus || !progressFill || !progressContainer) return;

  // 确保容器可见
  progressContainer.style.display = "block";

  progressTitle.textContent = title;
  progressStatus.textContent = status;

  if (isIndeterminate) {
    progressFill.classList.add("indeterminate");
    progressFill.style.width = "100%";
  } else {
    progressFill.classList.remove("indeterminate");
    // 限制百分比在 0-100 之间
    const safePercent = Math.min(100, Math.max(0, percent));
    progressFill.style.width = `${safePercent}%`;
  }

  if (fileInfo) fileInfo.style.display = "none";
  if (dropZone) dropZone.style.display = "none";
  const dzButtons = document.querySelector(".drop-zone-buttons") as HTMLElement;
  if (dzButtons) dzButtons.style.display = "none";

  if (isError) {
    progressFill.style.background = "var(--danger)";
    progressFill.style.boxShadow = "none";
  } else {
    progressFill.style.background = "linear-gradient(90deg, var(--primary) 0%, var(--secondary) 100%)";
    progressFill.style.boxShadow = "0 0 10px var(--primary-glow)";
  }
}

function showResult(title: string, message: string, isSuccess: boolean = true) {
  if (!resultTitle || !resultContent || !progressContainer || !resultContainer) return;

  resultTitle.textContent = title;
  resultContent.textContent = message;
  progressContainer.style.display = "none";
  resultContainer.style.display = "block";
  if (fileInfo) fileInfo.style.display = "none";

  const icon = resultContainer.querySelector(".result-icon") as SVGElement;
  if (icon) {
    icon.style.color = isSuccess ? "var(--success)" : "var(--danger)";
    if (isSuccess) icon.classList.remove("error"); else icon.classList.add("error");
  }
}

function resetUI() {
  currentPath = null;
  if (dropZone) dropZone.style.display = "block";
  const dzButtons = document.querySelector(".drop-zone-buttons") as HTMLElement;
  if (dzButtons) dzButtons.style.display = "flex";
  if (fileInfo) fileInfo.style.display = "none";
  if (progressContainer) progressContainer.style.display = "none";
  if (resultContainer) resultContainer.style.display = "none";

  // 重置按钮样式
  if (btnCompress) {
    btnCompress.disabled = true;
    btnCompress.classList.add("btn-primary");
    btnCompress.classList.remove("btn-secondary");
  }
  if (btnDecompress) {
    btnDecompress.disabled = true;
    btnDecompress.classList.add("btn-secondary");
    btnDecompress.classList.remove("btn-primary");
  }
}

// 等待DOM加载
if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initApp);
} else {
  initApp();
}

console.log("BearCompress script 加载完成");
