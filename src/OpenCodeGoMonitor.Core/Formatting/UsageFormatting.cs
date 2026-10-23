using System.Globalization;

namespace OpenCodeGoMonitor.Core.Formatting;

public static class UsageFormatting
{
    public static string PercentText(double usedPercent, bool hasUsage)
    {
        if (!hasUsage)
        {
            return "已用 0%";
        }

        if (usedPercent < 1d)
        {
            return "已用 <1%";
        }

        var value = Math.Min(100, (int)Math.Floor(usedPercent));
        return string.Create(CultureInfo.InvariantCulture, $"已用 {value}%");
    }

    public static string ResetText(DateTimeOffset? resetsAt, DateTimeOffset now)
    {
        if (resetsAt is null)
        {
            return "重置时间未知";
        }

        var remaining = resetsAt.Value - now;
        if (remaining <= TimeSpan.Zero)
        {
            return "即将重置";
        }

        if (remaining < TimeSpan.FromMinutes(1))
        {
            return "不到 1 分钟后重置";
        }

        var totalMinutes = (long)Math.Floor(remaining.TotalMinutes);
        var days = totalMinutes / (24 * 60);
        var hours = totalMinutes % (24 * 60) / 60;
        var minutes = totalMinutes % 60;

        if (days > 0)
        {
            return hours > 0 ? $"{days} 天 {hours} 小时后重置" : $"{days} 天后重置";
        }

        if (hours > 0)
        {
            return minutes > 0 ? $"{hours} 小时 {minutes} 分钟后重置" : $"{hours} 小时后重置";
        }

        return $"{minutes} 分钟后重置";
    }

    public static string Money(decimal amount)
    {
        return amount.ToString("0.00", CultureInfo.InvariantCulture);
    }
}

