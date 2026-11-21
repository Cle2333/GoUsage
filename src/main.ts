/**
 * 主窗口入口：把卡片、拖动、缩放、刷新循环串起来。
 * 行为参考 legacy/src/OpenCodeGoMonitor/MainWindow.xaml.cs。
 */

import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";

import { backend, toAppError } from "./lib/backend.ts";
import {
  applyOpacity,
  applySnapshot,
  createCard,
  setBusy,
  showError,
  showSuccess,
  updateCountdowns,
  type CardRefs,
  type ResizeDirection,
} from "./ui/card.ts";

const COUNTDOWN_INTERVAL_MS = 30_000;
const DEFAULT_REFRESH_SECONDS = 60;
/** 窗口移动/缩放后延迟多久落盘（对应原 MainWindow 的 450ms 防抖）。 */
const GEOMETRY_SAVE_DELAY_MS = 450;
/** 刷新间隔边界，与 src-tauri/src/settings.rs 的 MIN/MAX_REFRESH_SECONDS 保持一致。 */
const MIN_REFRESH_SECONDS = 15;
const MAX_REFRESH_SECONDS = 300;

let refs: CardRefs;
let refreshTimer: number | undefined;
let countdownTimer: number | undefined;
let isRefreshing = false;
let hasPromptedSettings = false;

async function main(): Promise<void> {
  refs = createCard();
  document.getElementById("app")!.appendChild(refs.root);

  bindHeaderDrag();
  bindResizeHandles();
  bindButtons();
  bindGeometryPersistence();

  countdownTimer = window.setInterval(() => updateCountdowns(refs), COUNTDOWN_INTERVAL_MS);

  // 先注册事件监听再接初始化请求：Tauri 事件不缓冲，
  // 放在 await 之后会漏掉启动期间的 tray-refresh / settings-changed。
  await listen("tray-refresh", () => void refresh()).catch((error) => {
    console.warn("注册 tray-refresh 监听失败", error);
  });
  await listen("settings-changed", () => void reloadSettings()).catch((error) => {
    console.warn("注册 settings-changed 监听失败", error);
  });
  await listen<string>("settings-load-failure", (event) => {
    showError(refs, event.payload.split("\n")[0] ?? "设置文件读取失败。");
  }).catch((error) => {
    console.warn("注册 settings-load-failure 监听失败", error);
  });

  try {
    const { settings } = await backend.loadSettings();
    applyOpacity(refs, settings.opacity);
    restartRefreshTimer(settings.refreshSeconds);
  } catch {
    // 非 Tauri 环境（例如浏览器里调样式）拿不到设置，用默认值继续渲染
    restartRefreshTimer(DEFAULT_REFRESH_SECONDS);
  }

  await refresh();
  await promptSettingsIfNeeded();
}

/* ---------- 窗口几何持久化 ---------- */

/**
 * 是否运行在 Tauri 里。
 *
 * `getCurrentWindow()` 会直接读 `window.__TAURI_INTERNALS__`，
 * 在浏览器里（自检模式）会抛 TypeError，所以调用前必须先判断。
 */
function isTauriRuntime(): boolean {
  return typeof (window as unknown as Record<string, unknown>)["__TAURI_INTERNALS__"] !== "undefined";
}

let geometryTimer: number | undefined;

/**
 * 移动或缩放后防抖保存窗口位置（原实现是 LocationChanged/SizeChanged + 450ms 防抖）。
 *
 * 注意不能用 `beforeunload`：关闭主窗口走的是 Rust 侧 `prevent_close` + `hide()`，
 * 页面根本不会卸载，那个回调永远不触发。
 */
function bindGeometryPersistence(): void {
  // 浏览器自检模式下没有 Tauri 运行时，getCurrentWindow() 会抛错
  if (!isTauriRuntime()) {
    return;
  }

  const persist = (): void => {
    if (geometryTimer !== undefined) {
      window.clearTimeout(geometryTimer);
    }
    geometryTimer = window.setTimeout(() => {
      geometryTimer = undefined;
      void backend.persistWindowGeometry().catch(() => {
        // 窗口正在销毁时忽略
      });
    }, GEOMETRY_SAVE_DELAY_MS);
  };

  void getCurrentWindow()
    .onMoved(persist)
    .catch(() => {});
  void getCurrentWindow()
    .onResized(persist)
    .catch(() => {});
}

/* ---------- 拖动与缩放 ---------- */

function bindHeaderDrag(): void {
  const header = refs.root.querySelector<HTMLElement>("#header");
  if (!header) {
    return;
  }

  header.addEventListener("mousedown", (event) => {
    // 与原 IsInsideButton 一致：点在按钮上不拖动窗口
    if (event.button !== 0 || (event.target as Element).closest("button")) {
      return;
    }
    void getCurrentWindow().startDragging().catch(() => {});
  });
}

function bindResizeHandles(): void {
  for (const handle of document.querySelectorAll<HTMLElement>(".resize-handle")) {
    handle.addEventListener("mousedown", (event) => {
      if (event.button !== 0) {
        return;
      }
      const direction = handle.dataset["direction"] as ResizeDirection | undefined;
      if (!direction) {
        return;
      }
      event.preventDefault();
      // Tauri 的 ResizeDirection 是字符串枚举，与这里的取值一致
      void getCurrentWindow().startResizeDragging(direction).catch(() => {});
    });
  }
}

/* ---------- 按钮 ---------- */

function bindButtons(): void {
  refs.root.querySelector("#settings-button")?.addEventListener("click", () => {
    void backend.openSettingsWindow();
  });

  refs.root.querySelector("#hide-button")?.addEventListener("click", () => {
    void backend.hideMainWindow();
  });

  refs.refreshButton.addEventListener("click", () => void refresh());
}

/* ---------- 刷新循环 ---------- */

async function refresh(): Promise<void> {
  if (isRefreshing) {
    return;
  }

  isRefreshing = true;
  setBusy(refs, true);

  try {
    const result = await backend.fetchStatus();
    applySnapshot(refs, result);
    showSuccess(refs, result);
  } catch (error) {
    const appError = toAppError(error);
    showError(refs, appError.message);
    // 无 Key 时自动弹设置窗（原行为）
    if (appError.kind === "configuration") {
      await promptSettingsIfNeeded();
    }
  } finally {
    isRefreshing = false;
    setBusy(refs, false);
  }
}

function restartRefreshTimer(seconds: number): void {
  if (refreshTimer !== undefined) {
    window.clearInterval(refreshTimer);
  }
  const clamped = Math.min(
    MAX_REFRESH_SECONDS,
    Math.max(MIN_REFRESH_SECONDS, Math.round(seconds || DEFAULT_REFRESH_SECONDS)),
  );
  refreshTimer = window.setInterval(() => void refresh(), clamped * 1000);
}

async function reloadSettings(): Promise<void> {
  try {
    const { settings } = await backend.loadSettings();
    applyOpacity(refs, settings.opacity);
    restartRefreshTimer(settings.refreshSeconds);
    await backend.applyAlwaysOnTop(settings.topmost);
  } catch {
    // 非 Tauri 环境忽略
  }
  await refresh();
}

async function promptSettingsIfNeeded(): Promise<void> {
  if (hasPromptedSettings) {
    return;
  }

  try {
    const info = await backend.detectKey(false);
    if (info.source !== null) {
      return;
    }

    await backend.openSettingsWindow();
    // 打开成功后才置位，否则窗口没开出来会永久失去自动提示
    hasPromptedSettings = true;
  } catch {
    // 非 Tauri 环境没有这些命令，静默跳过
  }
}

window.addEventListener("beforeunload", () => {
  if (refreshTimer !== undefined) {
    window.clearInterval(refreshTimer);
  }
  if (countdownTimer !== undefined) {
    window.clearInterval(countdownTimer);
  }
});

// 开发期快捷键：1 = 最小 330x226，2 = 最大 640x360，3 = 默认 372x236
if (import.meta.env.DEV) {
  window.addEventListener("keydown", (event) => {
    const sizes: Record<string, [number, number]> = {
      "1": [330, 226],
      "2": [640, 360],
      "3": [372, 236],
    };
    const size = sizes[event.key];
    if (size) {
      void import("@tauri-apps/api/core")
        .then(({ invoke }) =>
          invoke("debug_set_window_size", { width: size[0], height: size[1] }),
        )
        .catch(() => {});
    }
  });
}

void main();
