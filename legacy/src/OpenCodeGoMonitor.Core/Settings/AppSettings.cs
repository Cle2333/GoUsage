using System.Text.Json.Serialization;

namespace OpenCodeGoMonitor.Core.Settings;

public sealed class AppSettings
{
    public const int DefaultRefreshSeconds = 60;
    public const int MinRefreshSeconds = 15;
    public const int MaxRefreshSeconds = 300;
    public const double MinOpacity = 0.60;
    public const double MaxOpacity = 1.0;

    public double? WindowLeft { get; set; }

    public double? WindowTop { get; set; }

    public double? WindowWidth { get; set; }

    public double? WindowHeight { get; set; }

    public int RefreshSeconds { get; set; } = DefaultRefreshSeconds;

    public double Opacity { get; set; } = 0.97;

    public bool Topmost { get; set; } = true;

    public bool LaunchAtStartup { get; set; }

    public string? ProtectedApiKey { get; set; }

    [JsonIgnore]
    public bool HasStoredApiKey => !string.IsNullOrWhiteSpace(ProtectedApiKey);

    public void Normalize()
    {
        RefreshSeconds = Math.Clamp(RefreshSeconds, MinRefreshSeconds, MaxRefreshSeconds);
        Opacity = Math.Clamp(Opacity, MinOpacity, MaxOpacity);
    }
}

