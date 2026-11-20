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

const MIN_REFRESH_SECONDS = 15;
const MAX_REFRESH_SECONDS = 300;
const MIN_OPACITY_PERCENT = 60;
const MAX_OPACITY_PERCENT = 100;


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

  const payload = await backend.loadSettings();
  settings = payload.settings;
  storedKeyPresent = payload.hasStoredKey;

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

  refs.refreshSlider.addEventListener("input", () => {
    if (updatingSliders) {
      return;
    }
    // 吸附到 15 秒的整数倍
    const rounded = Math.round(Number(refs.refreshSlider.value) / 15) * 15;
    if (Math.abs(Number(refs.refreshSlider.value) - rounded) > 0.01) {
      updatingSliders = true;
      refs.refreshSlider.value = String(rounded);
      updatingSliders = false;
    }
    updateRefreshText();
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

async function updateSourceText(): Promise<void> {
  if (refs.apiKeyBox.value.trim().length > 0) {
    setSource("将使用手动输入的 Key，保存时验证", "accent");
    return;
  }

  if (!clearStoredKey && storedKeyPresent) {
    setSource("已保存的 Key 会在保存时再次验证", "secondary");
    return;
  }

  const info = await backend.detectKey(clearStoredKey);
  if (info.source === null) {
    setSource(
      clearStoredKey ? "保存后将清除已保存的 Key，且当前没有可替代来源" : "未找到本机 Key，可在上方粘贴",
      "danger",
    );
    return;
  }

  setSource(
    clearStoredKey ? `保存后改用：${info.source}` : `自动读取：${info.source}`,
    clearStoredKey ? "accent" : "secondary",
  );
}

function setSource(text: string, tone: "accent" | "secondary" | "danger"): void {
  refs.sourceText.textContent = text;
  refs.sourceText.style.color =
    tone === "accent" ? "var(--accent)" : tone === "danger" ? "var(--danger)" : "var(--text-secondary)";
}

async function detectKey(): Promise<void> {
  const info = await backend.detectKey(clearStoredKey);
  if (info.source === null) {
    setMessage("没有找到可用的 Key。请在上方手动粘贴 OpenCode API Key。", true);
  } else {
    setMessage(`已检测到 ${info.source} 中的 Key，保存时会再次验证。`, false);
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
  const typedKey = refs.apiKeyBox.value.trim();
  setBusy(true);
  setMessage("正在验证 Key 并读取额度…", false);

  try {
    // 先验证：拿不到额度就不写任何设置
    const result = await backend.verifyApiKey(typedKey);

    if (typedKey.length > 0) {
      await backend.saveApiKey(typedKey);
      storedKeyPresent = true;
      clearStoredKey = false;
    } else if (clearStoredKey) {
      await backend.clearApiKey();
      storedKeyPresent = false;
    }

    const launchAtStartup = refs.startup.checked;
    await syncAutostart(launchAtStartup);

    await backend.saveSettings({
      refreshSeconds: Number(refs.refreshSlider.value),
      opacity: Number(refs.opacitySlider.value) / 100,
      topmost: refs.topmost.checked,
      launchAtStartup,
    });

    const keyMessage =
      typedKey.length > 0
        ? "已保存手动 Key。"
        : clearStoredKey
          ? `已清除保存的 Key，继续使用 ${result.source}。`
          : `继续使用 ${result.source}。`;
    setMessage(
      `验证成功：${result.planName}，5 小时 ${percentText(result.fiveHour.usedPercent, result.fiveHour.usedMicroCents > 0)}。${keyMessage}`,
      false,
    );

    // 通知主窗口重读配置并刷新
    await emit("settings-changed");
    setBusy(false);
    await closeWindow();
  } catch (error) {
    setMessage(`保存设置失败：${toAppError(error).message}`, true);
    setBusy(false);
  }
}

async function readAutostartState(fallback: boolean): Promise<boolean> {
  try {
    return await isAutostartEnabled();
  } catch {
    // 开发模式下没有打包的 app bundle，插件会失败
    return fallback;
  }
}

async function syncAutostart(enabled: boolean): Promise<void> {
  try {
    if (enabled) {
      await enableAutostart();
    } else {
      await disableAutostart();
    }
  } catch {
    // 开发模式（npm run tauri dev）下写不了开机启动项，忽略即可
  }
}

async function openConsole(): Promise<void> {
  try {
    await openUrl("https://opencode.ai/console");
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
}

function setMessage(message: string, isError: boolean): void {
  refs.message.textContent = message;
  refs.message.style.color = isError ? "var(--danger)" : "var(--text-secondary)";
}

void main();
