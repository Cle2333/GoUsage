namespace OpenCodeGoMonitor.Core.Models;

public sealed record GoUsageWindow(
    DateTimeOffset? StartsAt,
    DateTimeOffset? ResetsAt,
    decimal LimitMicroCents,
    decimal UsedMicroCents)
{
    private const decimal MicroCentsPerDollar = 100_000_000m;

    public double UsedFraction => LimitMicroCents <= 0
        ? 0
        : Math.Clamp((double)(UsedMicroCents / LimitMicroCents), 0d, 1d);

    public double UsedPercent => UsedFraction * 100d;

    public int DisplayPercent => UsedMicroCents <= 0
        ? 0
        : Math.Max(0, (int)Math.Floor(UsedPercent));

    public decimal LimitUsd => LimitMicroCents / MicroCentsPerDollar;

    public decimal UsedUsd => UsedMicroCents / MicroCentsPerDollar;

    public decimal RemainingUsd => Math.Max(0m, LimitUsd - UsedUsd);
}

