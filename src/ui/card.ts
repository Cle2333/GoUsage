/**
 * 主卡片。结构与 legacy/src/OpenCodeGoMonitor/MainWindow.xaml 一一对应，
 * 三组额度由同一个渲染函数生成（原 XAML 是三段重复块）。
 */

import { money, percentText, resetText, fillColor } from "../lib/format.ts";
import type { StatusResult, UsageWindow } from "../lib/backend.ts";
import { icon } from "./icons.ts";

export interface MeterRefs {
  reset: HTMLElement;
  percent: HTMLElement;
  bar: HTMLElement;
  fill: HTMLElement;
  resetsAt: string | null;
  hasUsage: boolean;
}

export interface CardRefs {
  root: HTMLElement;
  plan: HTMLElement;
  statusDot: HTMLElement;
  footer: HTMLElement;
  refreshButton: HTMLButtonElement;
  meters: MeterRefs[];
}

/** 窗口外围的缩放热区。宽高与 MainWindow.xaml.cs 的 ResizeBorder=7 对应。 */
const RESIZE_HANDLES = [
  { className: "resize-n", direction: "North" },
  { className: "resize-s", direction: "South" },
  { className: "resize-w", direction: "West" },
  { className: "resize-e", direction: "East" },
  { className: "resize-nw", direction: "NorthWest" },
  { className: "resize-ne", direction: "NorthEast" },
  { className: "resize-sw", direction: "SouthWest" },
  { className: "resize-se", direction: "SouthEast" },
] as const;

export type ResizeDirection = (typeof RESIZE_HANDLES)[number]["direction"];

/** 三组额度的标签，顺序与原界面一致。 */
const METER_LABELS = ["5 小时", "本周", "本月"] as const;

export function createCard(): CardRefs {
  const root = document.createElement("div");
  root.className = "card";

  root.innerHTML = `
    <div class="header" id="header">
      <div class="logo">&gt;_</div>
      <div class="title-group">
        <span class="title">OpenCode Go</span>
        <span class="plan-badge" id="plan">Go</span>
      </div>
      <button class="icon-button" id="settings-button" title="设置" type="button">
        ${icon("settings")}
      </button>
      <button class="icon-button" id="hide-button" title="隐藏到托盘" type="button">
        ${icon("hide")}
      </button>
    </div>
    <div class="meters" id="meters"></div>
    <div class="footer">
      <div class="status-dot" id="status-dot"></div>
      <div class="footer-text" id="footer">正在读取额度…</div>
      <button class="icon-button small refresh-spinner" id="refresh-button" title="立即刷新" type="button">
        ${icon("refresh")}
      </button>
    </div>
  `;

  const metersContainer = root.querySelector<HTMLElement>("#meters")!;
  const meters = METER_LABELS.map((label, index) => createMeter(metersContainer, label, index));

  // 缩放热区挂在 body 上（固定定位），不参与卡片布局
  for (const handle of RESIZE_HANDLES) {
    const element = document.createElement("div");
    element.className = `resize-handle ${handle.className}`;
    element.dataset["direction"] = handle.direction;
    document.body.appendChild(element);
  }

  return {
    root,
    plan: root.querySelector<HTMLElement>("#plan")!,
    statusDot: root.querySelector<HTMLElement>("#status-dot")!,
    footer: root.querySelector<HTMLElement>("#footer")!,
    refreshButton: root.querySelector<HTMLButtonElement>("#refresh-button")!,
    meters,
  };
}

function createMeter(container: HTMLElement, label: string, index: number): MeterRefs {
  const root = document.createElement("div");
  root.className = "meter";
  root.dataset["index"] = String(index);
  root.innerHTML = `
    <div class="meter-head">
      <span class="meter-label">${label}</span>
      <span class="meter-reset">—</span>
      <span class="meter-percent">已用 —</span>
    </div>
    <div class="bar"><div class="bar-fill" style="width: 0"></div></div>
  `;
  container.appendChild(root);

  return {
    reset: root.querySelector<HTMLElement>(".meter-reset")!,
    percent: root.querySelector<HTMLElement>(".meter-percent")!,
    bar: root.querySelector<HTMLElement>(".bar")!,
    fill: root.querySelector<HTMLElement>(".bar-fill")!,
    resetsAt: null,
    hasUsage: false,
  };
}

/** 把一次查询结果渲染到卡片上。对应原 ApplySnapshot + ApplyWindow。 */
export function applySnapshot(refs: CardRefs, result: StatusResult): void {
  refs.plan.textContent = result.planName;

  applyWindow(refs.meters[0]!, result.fiveHour, METER_LABELS[0]);
  applyWindow(refs.meters[1]!, result.week, METER_LABELS[1]);
  applyWindow(refs.meters[2]!, result.month, METER_LABELS[2]);

  updateCountdowns(refs);
}

function applyWindow(
  meter: MeterRefs,
  usageWindow: UsageWindow,
  label: string,
): void {
  meter.hasUsage = usageWindow.usedMicroCents > 0;
  meter.resetsAt = usageWindow.resetsAt;

  meter.percent.textContent = percentText(usageWindow.usedPercent, meter.hasUsage);
  meter.reset.textContent = resetText(usageWindow.resetsAt, new Date());

  // 用百分比宽度而不是像素：窗口缩放时浏览器会自己重排，
  // 不会像写死 px 那样留到下次刷新（最长 5 分钟）才更新。
  if (usageWindow.usedFraction <= 0) {
    // 原 UsageBar 在 fraction <= 0 时直接 return，不画任何填充
    meter.fill.style.width = "0%";
  } else {
    // 保证极小比例也有约 1 个轨道高度的可见宽度
    meter.fill.style.width = `max(${(usageWindow.usedFraction * 100).toFixed(2)}%, var(--bar-height, 6px))`;
  }
  meter.fill.style.background = `var(--${fillColor(usageWindow.usedPercent)})`;

  const tooltip =
    `${label}：已用 $${money(usageWindow.usedUsd)} / $${money(usageWindow.limitUsd)}` +
    `\n剩余 $${money(usageWindow.remainingUsd)}`;
  meter.percent.title = tooltip;
  meter.reset.title = tooltip;
  meter.bar.title = tooltip;
}

/** 每 30 秒刷新一次倒计时文本。对应原 UpdateCountdowns。 */
export function updateCountdowns(refs: CardRefs): void {
  const now = new Date();
  for (const meter of refs.meters) {
    meter.reset.textContent = resetText(meter.resetsAt, now);
  }
}

/** 成功状态的页脚。 */
export function showSuccess(refs: CardRefs, result: StatusResult): void {
  refs.statusDot.style.background = "var(--accent)";
  refs.footer.classList.remove("error");
  refs.footer.style.color = "";

  const fetched = new Date(result.fetchedAt);
  const valid = !Number.isNaN(fetched.getTime());
  // 页脚与提示用同一份格式化结果，避免一处 "刚刚"、一处 "Invalid Date"
  const time = valid
    ? fetched.toLocaleTimeString("zh-CN", { hour12: false })
    : "刚刚";
  const detail = valid
    ? fetched.toLocaleString("zh-CN", { hour12: false })
    : "未知时间";

  refs.footer.textContent = `更新于 ${time} · ${result.source}`;
  refs.footer.title = `数据来源：${result.source}\n上次刷新：${detail}`;
}

/** 失败状态：状态点变红、页脚显示中文错误文案。 */
export function showError(refs: CardRefs, message: string): void {
  refs.statusDot.style.background = "var(--danger)";
  refs.footer.classList.add("error");
  refs.footer.textContent = message;
  refs.footer.title = message;
}

/** 忙碌态：状态点变黄 + 刷新图标旋转。对应原 SetBusyState。 */
export function setBusy(refs: CardRefs, busy: boolean): void {
  refs.refreshButton.disabled = busy;
  refs.refreshButton.classList.toggle("spinning", busy);
  if (busy) {
    refs.statusDot.style.background = "var(--warning)";
  }
}

/** 应用窗口不透明度（原 Window.Opacity 的等价物）。 */
export function applyOpacity(refs: CardRefs, opacity: number): void {
  refs.root.style.setProperty("--window-opacity", String(opacity));
}
