import { describe, expect, it } from "vitest";
import { fillColor, money, percentText, resetText } from "./format.ts";

/**
 * 这些断言逐条搬自 legacy/tests/OpenCodeGoMonitor.Tests/Program.cs，
 * 保证前端展示与原 WPF 实现完全一致。
 */

describe("percentText（原 TestPercentFormatting）", () => {
  it("19.852 向下取整", () => {
    expect(percentText(19.852, true)).toBe("已用 19%");
  });

  it("零使用", () => {
    expect(percentText(0, false)).toBe("已用 0%");
  });

  it("不足 1%", () => {
    expect(percentText(0.7, true)).toBe("已用 <1%");
  });

  it("封顶", () => {
    expect(percentText(125, true)).toBe("已用 100%");
  });

  it("有使用但比例恰为 0 时仍走 <1% 分支", () => {
    // 原实现只按 usedPercent < 1 判断，不额外看 hasUsage
    expect(percentText(0, true)).toBe("已用 <1%");
  });
});

describe("resetText（原 TestResetFormatting）", () => {
  const now = new Date("2026-10-23T05:30:00Z");

  it("小时窗口", () => {
    expect(resetText("2026-10-23T09:31:00Z", now)).toBe("4 小时 1 分钟后重置");
  });

  it("天窗口", () => {
    expect(resetText("2026-10-26T00:00:00Z", now)).toBe("2 天 18 小时后重置");
  });

  it("分钟窗口", () => {
    expect(resetText(new Date(now.getTime() + 42 * 60_000).toISOString(), now)).toBe("42 分钟后重置");
  });

  it("秒窗口", () => {
    expect(resetText(new Date(now.getTime() + 30_000).toISOString(), now)).toBe("不到 1 分钟后重置");
  });

  it("已过期", () => {
    expect(resetText(new Date(now.getTime() - 1000).toISOString(), now)).toBe("即将重置");
  });

  it("缺少重置时间", () => {
    expect(resetText(null, now)).toBe("重置时间未知");
  });

  it("整天省略小时", () => {
    expect(resetText(new Date(now.getTime() + 2 * 86_400_000).toISOString(), now)).toBe("2 天后重置");
  });

  it("整小时省略分钟", () => {
    expect(resetText(new Date(now.getTime() + 4 * 3_600_000).toISOString(), now)).toBe("4 小时后重置");
  });

  it("非法时间字符串按未知处理", () => {
    expect(resetText("not-a-date", now)).toBe("重置时间未知");
  });
});

describe("money（原金额格式断言）", () => {
  it("保留两位小数", () => {
    expect(money(12.345)).toBe("12.35");
  });

  it("整数补两位", () => {
    expect(money(3)).toBe("3.00");
  });
});

describe("fillColor（原 ApplyWindow 阈值）", () => {
  it("低于 70% 用强调色", () => {
    expect(fillColor(69.9)).toBe("accent");
  });

  it("达到 70% 用警告色", () => {
    expect(fillColor(70)).toBe("warning");
  });

  it("达到 90% 用危险色", () => {
    expect(fillColor(90)).toBe("danger");
  });
});
