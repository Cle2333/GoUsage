/**
 * 界面自检用的假数据。只在 `VITE_MOCK=1` 时由 backend.ts 动态导入，
 * 生产构建不会打包这个文件。
 *
 * 数值刻意覆盖三档进度条颜色：5 小时绿、本周黄、本月红。
 */

import type { StatusResult, UsageWindow } from "./backend.ts";

function usageWindow(
  usedMicroCents: number,
  limitMicroCents: number,
  resetsAt: string,
): UsageWindow {
  const usedFraction = Math.min(1, usedMicroCents / limitMicroCents);
  const usedPercent = usedFraction * 100;
  return {
    startsAt: null,
    resetsAt,
    limitMicroCents,
    usedMicroCents,
    usedFraction,
    usedPercent,
    displayPercent: usedMicroCents > 0 ? Math.floor(usedPercent) : 0,
    limitUsd: limitMicroCents / 100_000_000,
    usedUsd: usedMicroCents / 100_000_000,
    remainingUsd: Math.max(0, (limitMicroCents - usedMicroCents) / 100_000_000),
  };
}

export function mockStatus(): StatusResult {
  const now = Date.now();
  return {
    product: "go",
    planName: "Go",
    paymentMethodKind: "alipay",
    accessStartsAt: null,
    accessEndsAt: null,
    fetchedAt: new Date(now).toISOString(),
    source: "界面自检（mock）",
    fiveHour: usageWindow(
      88_874_915,
      1_200_000_000,
      new Date(now + 4 * 3_600_000 + 60_000).toISOString(),
    ),
    week: usageWindow(
      2_400_000_000,
      3_000_000_000,
      new Date(now + 2 * 86_400_000).toISOString(),
    ),
    month: usageWindow(
      5_640_000_000,
      6_000_000_000,
      new Date(now + 26 * 86_400_000).toISOString(),
    ),
  };
}
