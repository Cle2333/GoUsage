using System.Globalization;
using System.Text.Json;
using OpenCodeGoMonitor.Core.Models;

namespace OpenCodeGoMonitor.Core.Services;

public static class GoStatusParser
{
    public static GoUsageSnapshot Parse(string json, DateTimeOffset fetchedAt)
    {
        if (string.IsNullOrWhiteSpace(json))
        {
            throw new GoUsageException("OpenCode 返回了空响应。", GoUsageErrorKind.Protocol);
        }

        try
        {
            using var document = JsonDocument.Parse(json);
            var root = document.RootElement;

            if (!root.TryGetProperty("access", out var access) || access.ValueKind != JsonValueKind.Object)
            {
                throw new GoUsageException("当前账号没有可用的 OpenCode Go 订阅。", GoUsageErrorKind.NotSubscribed);
            }

            if (!access.TryGetProperty("meters", out var meters) || meters.ValueKind != JsonValueKind.Object)
            {
                throw new GoUsageException("OpenCode 返回的额度数据缺少 meters。", GoUsageErrorKind.Protocol);
            }

            if (!meters.TryGetProperty("fiveHour", out var fiveHour)
                || !meters.TryGetProperty("week", out var week)
                || !meters.TryGetProperty("month", out var month))
            {
                throw new GoUsageException("OpenCode 返回的额度窗口不完整。", GoUsageErrorKind.Protocol);
            }

            return new GoUsageSnapshot(
                Product: GetString(root, "product") ?? "go",
                PaymentMethodKind: GetString(root, "paymentMethodKind"),
                AccessStartsAt: GetDateTimeOffset(access, "startsAt"),
                AccessEndsAt: GetDateTimeOffset(access, "endsAt"),
                FetchedAt: fetchedAt,
                FiveHour: ParseWindow(fiveHour),
                Week: ParseWindow(week),
                Month: ParseWindow(month));
        }
        catch (GoUsageException)
        {
            throw;
        }
        catch (Exception exception) when (exception is JsonException or InvalidOperationException
            or FormatException or OverflowException)
        {
            throw new GoUsageException("OpenCode 返回了无法识别的数据格式。", GoUsageErrorKind.Protocol, innerException: exception);
        }
    }

    private static GoUsageWindow ParseWindow(JsonElement element)
    {
        if (element.ValueKind != JsonValueKind.Object)
        {
            throw new GoUsageException("OpenCode 返回了无效的额度窗口。", GoUsageErrorKind.Protocol);
        }

        var limit = ReadDecimal(element, "limitMicroCents");
        var used = ReadDecimal(element, "usedMicroCents");
        if (limit <= 0 || used < 0)
        {
            throw new GoUsageException("OpenCode 返回的额度数值无效。", GoUsageErrorKind.Protocol);
        }

        return new GoUsageWindow(
            StartsAt: GetDateTimeOffset(element, "startsAt"),
            ResetsAt: GetDateTimeOffset(element, "resetsAt"),
            LimitMicroCents: limit,
            UsedMicroCents: used);
    }

    private static string? GetString(JsonElement element, string propertyName)
    {
        return element.TryGetProperty(propertyName, out var value) && value.ValueKind == JsonValueKind.String
            ? value.GetString()
            : null;
    }

    private static DateTimeOffset? GetDateTimeOffset(JsonElement element, string propertyName)
    {
        var text = GetString(element, propertyName);
        if (string.IsNullOrWhiteSpace(text))
        {
            return null;
        }

        return DateTimeOffset.TryParse(
            text,
            CultureInfo.InvariantCulture,
            DateTimeStyles.AssumeUniversal | DateTimeStyles.AdjustToUniversal,
            out var value)
            ? value
            : null;
    }

    private static decimal ReadDecimal(JsonElement element, string propertyName)
    {
        if (!element.TryGetProperty(propertyName, out var value))
        {
            throw new GoUsageException($"OpenCode 返回的额度数据缺少 {propertyName}。", GoUsageErrorKind.Protocol);
        }

        if (value.ValueKind == JsonValueKind.String)
        {
            if (decimal.TryParse(
                    value.GetString(),
                    NumberStyles.Number,
                    CultureInfo.InvariantCulture,
                    out var parsed))
            {
                return parsed;
            }

            throw new GoUsageException($"OpenCode 返回的 {propertyName} 不是有效数字。", GoUsageErrorKind.Protocol);
        }

        if (value.ValueKind == JsonValueKind.Number)
        {
            try
            {
                return value.GetDecimal();
            }
            catch (FormatException exception)
            {
                throw new GoUsageException($"OpenCode 返回的 {propertyName} 超出可表示范围。", GoUsageErrorKind.Protocol, innerException: exception);
            }
        }

        throw new GoUsageException($"OpenCode 返回的 {propertyName} 类型无效。", GoUsageErrorKind.Protocol);
    }
}

