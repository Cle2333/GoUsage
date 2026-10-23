namespace OpenCodeGoMonitor.Core.Models;

public sealed record GoUsageSnapshot(
    string Product,
    string? PaymentMethodKind,
    DateTimeOffset? AccessStartsAt,
    DateTimeOffset? AccessEndsAt,
    DateTimeOffset FetchedAt,
    GoUsageWindow FiveHour,
    GoUsageWindow Week,
    GoUsageWindow Month)
{
    public string PlanName => Product switch
    {
        "go" => "Go",
        "go-plus" => "Go Plus",
        _ => string.IsNullOrWhiteSpace(Product) ? "Go" : Product
    };
}

