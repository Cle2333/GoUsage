/**
 * 逐字对齐 legacy/src/OpenCodeGoMonitor.Core/Formatting/UsageFormatting.cs。
 * 所有断言在 src/lib/format.test.ts 里原样搬自原 C# 测试。
 */

/** 已用量百分比文本。`hasUsage` 对应原代码的 `UsedMicroCents > 0`。 */
export function percentText(usedPercent: number, hasUsage: boolean): string {
  if (!hasUsage) {
    return "已用 0%";
  }

  if (usedPercent < 1) {
    return "已用 <1%";
  }

  const value = Math.min(100, Math.floor(usedPercent));
  return `已用 ${value}%`;
}

/** 重置倒计时文本。 */
export function resetText(resetsAt: string | null, now: Date): string {
  if (resetsAt === null) {
    return "重置时间未知";
  }

  const target = new Date(resetsAt);
  if (Number.isNaN(target.getTime())) {
    return "重置时间未知";
  }

  const remaining = target.getTime() - now.getTime();
  if (remaining <= 0) {
    return "即将重置";
  }

  if (remaining < 60_000) {
    return "不到 1 分钟后重置";
  }

  const totalMinutes = Math.floor(remaining / 60_000);
  const days = Math.floor(totalMinutes / (24 * 60));
  const hours = Math.floor((totalMinutes % (24 * 60)) / 60);
  const minutes = totalMinutes % 60;

  if (days > 0) {
    return hours > 0 ? `${days} 天 ${hours} 小时后重置` : `${days} 天后重置`;
  }

  if (hours > 0) {
    return minutes > 0 ? `${hours} 小时 ${minutes} 分钟后重置` : `${hours} 小时后重置`;
  }

  return `${minutes} 分钟后重置`;
}

/** 金额，固定两位小数。 */
export function money(amount: number): string {
  return amount.toFixed(2);
}

/** 进度条填充色档位：>=90% 危险、>=70% 警告、其余强调色。 */
export function fillColor(usedPercent: number): "danger" | "warning" | "accent" {
  if (usedPercent >= 90) {
    return "danger";
  }
  if (usedPercent >= 70) {
    return "warning";
  }
  return "accent";
}
