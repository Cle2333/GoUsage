/**
 * 设置窗口。结构与 legacy/src/OpenCodeGoMonitor/SettingsWindow.xaml 一一对应。
 *
 * 保存流程照抄原实现：先请求一次额度接口验证 Key，成功才写盘；
 * 失败只报错，不落任何设置（避免把坏 Key 存进去）。
 */

import { getCurrentWindow } from "@tauri-apps/api/window";
import { emit } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { enable as enableAutostart, disable as disableAutostart, isEnabled as isAutostartEnabled } from "@tauri-apps/plugin-autostart";

import { backend, toAppError, type AppSettings } from "./lib/backend.ts";
import { percentText } from "./lib/format.ts";
import { icon } from "./ui/icons.ts";

/** OpenCode 控制台地址，与 README / client.rs 的接口说明对应。 */
const CONSOLE_URL = "https://opencode.ai/console";
const MIN_REFRESH_SECONDS = 15;
const MAX_REFRESH_SECONDS = 300;
const MIN_OPACITY_PERCENT = 60;
const MAX_OPACITY_PERCENT = 100;

/** 读取失败时的兜底值，与 src-tauri/src/settings.rs 的默认值一致。 */
const DEFAULT_SETTINGS: AppSettings = {
  windowLeft: null,
  windowTop: null,
  windowWidth: null,
  windowHeight: null,
  refreshSeconds: 60,
  opacity: 0.97,
  topmost: false,
  launchAtStartup: false,
};


interface Refs {
  apiKeyBox: HTMLInputElement;
  sourceText: HTMLElement;
  refreshSlider: HTMLInputElement;
  refreshValue: HTMLElement;
  opacitySlider: HTMLInputElement;
  opacityValue: HTMLElement;
  topmost: HTMLInputElement;
  startup: HTMLInputElement;
  message: HTMLElement;
  saveButton: HTMLButtonElement;
  cancelButton: HTMLButtonElement;
}

let refs: Refs;
let settings: AppSettings;
let storedKeyPresent = false;
let clearStoredKey = false;
let updatingSliders = false;

async function main(): Promise<void> {
  buildMarkup();
  bindEvents();

  // 读设置失败不能留一个空窗口：退回默认值并把滑块初始化好，
  // 同时在消息区明确告诉用户保存会覆盖原设置。
  let loadError: unknown = null;
  try {
    const payload = await backend.loadSettings();
    settings = payload.settings;
    storedKeyPresent = payload.hasStoredKey;
  } catch (error) {
    loadError = error;
    settings = DEFAULT_SETTINGS;
    storedKeyPresent = false;
  }

  refs.refreshSlider.min = String(MIN_REFRESH_SECONDS);
  refs.refreshSlider.max = String(MAX_REFRESH_SECONDS);
  refs.opacitySlider.min = String(MIN_OPACITY_PERCENT);
  refs.opacitySlider.max = String(MAX_OPACITY_PERCENT);

  updatingSliders = true;
  refs.refreshSlider.value = String(
    Math.min(MAX_REFRESH_SECONDS, Math.max(MIN_REFRESH_SECONDS, settings.refreshSeconds)),
  );
  refs.opacitySlider.value = String(
    Math.min(
      MAX_OPACITY_PERCENT,
      Math.max(MIN_OPACITY_PERCENT, Math.round(settings.opacity * 100)),
    ),
  );
  updatingSliders = false;

  refs.topmost.checked = settings.topmost;
  refs.startup.checked = await readAutostartState(settings.launchAtStartup);

  updateRefreshText();
  updateOpacityText();
  await updateSourceText();

  if (loadError !== null) {
    setMessage(`读取设置失败：${toAppError(loadError).message}`, true);
  }
}

function buildMarkup(): void {
  const root = document.createElement("div");
  root.className = "card settings-card";
  root.innerHTML = `
    <div class="settings-header" id="settings-header">
      <div>
        <div class="settings-title">设置</div>
        <div class="settings-subtitle">OpenCode Go 额度监视器</div>
      </div>
      <button class="icon-button" id="close-button" title="关闭" type="button">
        ${icon("close")}
      </button>
    </div>

    <div class="settings-scroll">
      <div class="section-label">数据源</div>
      <p class="section-hint">
        Key 仅保存在本机，使用系统凭据库加密（macOS 钥匙串 / Windows 凭据管理器）。
        留空时会自动从 CC Switch 或环境变量读取。
      </p>

      <div class="field-label">API Key</div>
      <input class="password-input" id="api-key" type="password" autocomplete="off" spellcheck="false" />

      <div class="button-row">
        <button class="secondary-button" id="detect-button" type="button">检测本机 Key</button>
        <button class="secondary-button" id="clear-button" type="button">清除已保存的 Key</button>
        <span class="source-text" id="source-text"></span>
      </div>

      <div class="divider"></div>

      <div class="slider-head">
        <span class="field-label">刷新间隔</span>
        <span class="slider-value" id="refresh-value"></span>
      </div>
      <input class="slider" id="refresh-slider" type="range" step="15" />
      <div class="field-hint">15 秒 – 5 分钟，默认 60 秒</div>

      <div class="slider-head">
        <span class="field-label">窗口不透明度</span>
        <span class="slider-value" id="opacity-value"></span>
      </div>
      <input class="slider" id="opacity-slider" type="range" step="1" />

      <label class="checkbox">
        <input type="checkbox" id="topmost" />
        <span class="checkbox-box"></span>
        <span>始终显示在最上层</span>
      </label>

      <label class="checkbox">
        <input type="checkbox" id="startup" />
        <span class="checkbox-box"></span>
        <span>开机自动启动（静默进入托盘）</span>
      </label>

      <button class="secondary-button" id="console-button" type="button">
        打开 OpenCode 控制台 ↗
      </button>

      <p class="message" id="message">保存前会先请求一次额度接口，验证 Key 是否可用。</p>
    </div>

    <div class="settings-footer">
      <span class="footer-brand">OpenCode Go Monitor</span>
      <button class="secondary-button" id="cancel-button" type="button">取消</button>
      <button class="primary-button" id="save-button" type="button">测试并保存</button>
    </div>
  `;

  document.getElementById("app")!.appendChild(root);

  refs = {
    apiKeyBox: root.querySelector<HTMLInputElement>("#api-key")!,
    sourceText: root.querySelector<HTMLElement>("#source-text")!,
    refreshSlider: root.querySelector<HTMLInputElement>("#refresh-slider")!,
    refreshValue: root.querySelector<HTMLElement>("#refresh-value")!,
    opacitySlider: root.querySelector<HTMLInputElement>("#opacity-slider")!,
    opacityValue: root.querySelector<HTMLElement>("#opacity-value")!,
    topmost: root.querySelector<HTMLInputElement>("#topmost")!,
    startup: root.querySelector<HTMLInputElement>("#startup")!,
    message: root.querySelector<HTMLElement>("#message")!,
    saveButton: root.querySelector<HTMLButtonElement>("#save-button")!,
    cancelButton: root.querySelector<HTMLButtonElement>("#cancel-button")!,
  };

  // 标题栏拖动（顶栏除关闭按钮外都可拖）
  const header = root.querySelector<HTMLElement>("#settings-header")!;
  header.addEventListener("mousedown", (event) => {
    if (event.button !== 0 || (event.target as Element).closest("button")) {
      return;
    }
    void getCurrentWindow().startDragging().catch(() => {});
  });
}

function bindEvents(): void {
  document.querySelector("#close-button")?.addEventListener("click", () => void closeWindow());
  refs.cancelButton.addEventListener("click", () => void closeWindow());

  refs.apiKeyBox.addEventListener("input", () => {
    if (refs.apiKeyBox.value.trim().length > 0) {
      clearStoredKey = false;
    }
    void updateSourceText();
  });

  // range 的 step 已经是 REFRESH_STEP_SECONDS 且 min 等于它本身，
  // 浏览器只会给出 15 的整数倍，不需要再手工吸附。
  refs.refreshSlider.addEventListener("input", () => {
    if (!updatingSliders) {
      updateRefreshText();
    }
  });

  refs.opacitySlider.addEventListener("input", () => {
    if (!updatingSliders) {
      updateOpacityText();
    }
  });

  document.querySelector("#detect-button")?.addEventListener("click", () => void detectKey());
  document.querySelector("#clear-button")?.addEventListener("click", () => void clearKey());
  document.querySelector("#console-button")?.addEventListener("click", () => void openConsole());
  refs.saveButton.addEventListener("click", () => void save());
}

/** 防止慢响应覆盖新状态：每次调用递增，回来时比对。 */
let sourceRequestSeq = 0;

async function updateSourceText(): Promise<void> {
  if (refs.apiKeyBox.value.trim().length > 0) {
    setSource("将使用手动输入的 Key，保存时验证", "accent");
    return;
  }

  if (!clearStoredKey && storedKeyPresent) {
    setSource("已保存的 Key 会在保存时再次验证", "secondary");
    return;
  }

  const requestId = ++sourceRequestSeq;
  const ignoreStoredSnapshot = clearStoredKey;

  let info: Awaited<ReturnType<typeof backend.detectKey>>;
  try {
    info = await backend.detectKey(ignoreStoredSnapshot);
  } catch (error) {
    if (requestId === sourceRequestSeq) {
      setSource(`无法读取本机 Key：${toAppError(error).message}`, "danger");
    }
    return;
  }

  // 期间用户又改动了输入框或清除标记，丢弃这份过期结果
  if (
    requestId !== sourceRequestSeq ||
    ignoreStoredSnapshot !== clearStoredKey ||
    refs.apiKeyBox.value.trim().length > 0
  ) {
    return;
  }

  if (info.source === null) {
    setSource(
      ignoreStoredSnapshot
        ? "保存后将清除已保存的 Key，且当前没有可替代来源"
        : "未找到本机 Key，可在上方粘贴",
      "danger",
    );
    return;
  }

  setSource(
    ignoreStoredSnapshot ? `保存后改用：${info.source}` : `自动读取：${info.source}`,
    ignoreStoredSnapshot ? "accent" : "secondary",
  );
}

type SourceTone = "accent" | "secondary" | "danger";

const SOURCE_TONE_COLORS: Record<SourceTone, string> = {
  accent: "var(--accent)",
  secondary: "var(--text-secondary)",
  danger: "var(--danger)",
};

function setSource(text: string, tone: SourceTone): void {
  refs.sourceText.textContent = text;
  refs.sourceText.style.color = SOURCE_TONE_COLORS[tone];
}

async function detectKey(): Promise<void> {
  try {
    const info = await backend.detectKey(clearStoredKey);
    if (info.source === null) {
      setMessage("没有找到可用的 Key。请在上方手动粘贴 OpenCode API Key。", true);
    } else {
      setMessage(`已检测到 ${info.source} 中的 Key，保存时会再次验证。`, false);
    }
  } catch (error) {
    setMessage(`检测失败：${toAppError(error).message}`, true);
  }
  await updateSourceText();
}

async function clearKey(): Promise<void> {
  if (!storedKeyPresent) {
    setMessage("当前没有保存的 Key。", true);
    return;
  }

  clearStoredKey = true;
  refs.apiKeyBox.value = "";
  setMessage("保存后会清除本机保存的 Key。", false);
  await updateSourceText();
}

async function save(): Promise<void> {
  // 先把意图快照下来：await 期间用户仍可能改动界面，
  // 读取实时状态会导致「验证的是 A、保存的是 B」。
  const typedKey = refs.apiKeyBox.value.trim();
  const shouldClearStored = clearStoredKey;
  const launchAtStartup = refs.startup.checked;
  const refreshSeconds = Number(refs.refreshSlider.value);
  const opacity = Number(refs.opacitySlider.value) / 100;
  const topmost = refs.topmost.checked;

  setBusy(true);
  setMessage("正在验证 Key 并读取额度…", false);

  // 1. 先验证。清除已保存 Key 时验证的是「清除后会用的来源」，
  //    所以即使旧 Key 已失效也能走完清除流程。
  let result: Awaited<ReturnType<typeof backend.verifyApiKey>>;
  try {
    result = await backend.verifyApiKey(typedKey, shouldClearStored);
  } catch (error) {
    setMessage(`验证失败：${toAppError(error).message}`, true);
    setBusy(false);
    return;
  }

  // 2. 落到本机存储。凭据库可能不可用，返回值必须检查。
  try {
    if (typedKey.length > 0) {
      const stored = await backend.saveApiKey(typedKey);
      if (!stored) {
        setMessage("无法写入系统凭据库，Key 未保存。", true);
        setBusy(false);
        return;
      }
      storedKeyPresent = true;
      clearStoredKey = false;
    } else if (shouldClearStored) {
      const cleared = await backend.clearApiKey();
      if (!cleared) {
        setMessage("无法从系统凭据库删除 Key。", true);
        setBusy(false);
        return;
      }
      storedKeyPresent = false;
      clearStoredKey = false;
    }
  } catch (error) {
    setMessage(`保存 Key 失败：${toAppError(error).message}`, true);
    setBusy(false);
    return;
  }

  // 3. 设置与开机启动
  await syncAutostart(launchAtStartup, setMessage);

  try {
    await backend.saveSettings({ refreshSeconds, opacity, topmost, launchAtStartup });
  } catch (error) {
    setMessage(`保存设置失败：${toAppError(error).message}`, true);
    setBusy(false);
    return;
  }

  let keyMessage = `继续使用 ${result.source}。`;
  if (typedKey.length > 0) {
    keyMessage = "已保存手动 Key。";
  } else if (shouldClearStored) {
    keyMessage = `已清除保存的 Key，改用 ${result.source}。`;
  }

  setMessage(
    `验证成功：${result.planName}，5 小时 ${percentText(result.fiveHour.usedPercent, result.fiveHour.usedMicroCents > 0)}。${keyMessage}`,
    false,
  );

  // 通知主窗口重读配置并刷新；关闭失败不影响已成功的保存
  await emit("settings-changed").catch(() => {});
  setBusy(false);
  await closeWindow().catch(() => {});
}

async function readAutostartState(fallback: boolean): Promise<boolean> {
  try {
    return await isAutostartEnabled();
  } catch {
    // 开发模式下没有打包的 app bundle，插件会失败
    return fallback;
  }
}

/**
 * 同步开机启动项。
 *
 * 失败时通过 `report` 告知调用方（写入设置前就该知道），
 * 但不阻止保存——`launchAtStartup` 是用户意图，实际注册可能受限。
 */
async function syncAutostart(
  enabled: boolean,
  report: (message: string, isError: boolean) => void,
): Promise<void> {
  try {
    if (enabled) {
      await enableAutostart();
    } else {
      await disableAutostart();
    }
  } catch (error) {
    report(`开机启动未能应用：${toAppError(error).message}`, true);
  }
}

async function openConsole(): Promise<void> {
  try {
    await openUrl(CONSOLE_URL);
  } catch (error) {
    setMessage(`无法打开浏览器：${toAppError(error).message}`, true);
  }
}

async function closeWindow(): Promise<void> {
  await getCurrentWindow().close();
}

function updateRefreshText(): void {
  refs.refreshValue.textContent = `${Math.round(Number(refs.refreshSlider.value))} 秒`;
  updateSliderFill(refs.refreshSlider);
}

function updateOpacityText(): void {
  refs.opacityValue.textContent = `${Math.round(Number(refs.opacitySlider.value))}%`;
  updateSliderFill(refs.opacitySlider);
}

/** 让 range 的已选段按比例着色（原生 range 没有「已填充轨道」伪元素）。 */
function updateSliderFill(slider: HTMLInputElement): void {
  const min = Number(slider.min);
  const max = Number(slider.max);
  const value = Number(slider.value);
  const ratio = max > min ? (value - min) / (max - min) : 0;
  slider.style.setProperty("--fill", `${Math.round(ratio * 100)}%`);
}

function setBusy(busy: boolean): void {
  refs.saveButton.disabled = busy;
  refs.saveButton.textContent = busy ? "验证中…" : "测试并保存";
  refs.cancelButton.disabled = busy;
  // 验证期间锁住所有会改变意图的控件，否则 await 回来后读到的是新状态
  refs.apiKeyBox.disabled = busy;
  refs.refreshSlider.disabled = busy;
  refs.opacitySlider.disabled = busy;
  refs.topmost.disabled = busy;
  refs.startup.disabled = busy;
  for (const id of ["#detect-button", "#clear-button", "#close-button"]) {
    const button = document.querySelector<HTMLButtonElement>(id);
    if (button) {
      button.disabled = busy;
    }
  }
}

function setMessage(message: string, isError: boolean): void {
  refs.message.textContent = message;
  refs.message.style.color = isError ? "var(--danger)" : "var(--text-secondary)";
}

void main();
