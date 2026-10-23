namespace OpenCodeGoMonitor.Core.Models;

public sealed record GoUsageWindow(
    DateTimeOffset? StartsAt,
    DateTimeOffset? ResetsAt,
    decimal LimitMicroCents,
    decimal UsedMicroCents)
{
    private const decimal MicroCentsPerDollar = 100_000_000m;

    public double UsedFraction
    {
        get
        {
            if (LimitMicroCents <= 0 || UsedMicroCents <= 0)
            {
                return 0d;
            }

            var fraction = (double)UsedMicroCents / (double)LimitMicroCents;
            return double.IsFinite(fraction) ? Math.Clamp(fraction, 0d, 1d) : 0d;
        }
    }

    public double UsedPercent => UsedFraction * 100d;

    public int DisplayPercent => UsedMicroCents <= 0
        ? 0
        : Math.Max(0, (int)Math.Floor(UsedPercent));

    public decimal LimitUsd => LimitMicroCents / MicroCentsPerDollar;

    public decimal UsedUsd => UsedMicroCents / MicroCentsPerDollar;

    public decimal RemainingUsd => Math.Max(0m, LimitUsd - UsedUsd);
}

