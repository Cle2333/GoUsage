using System.Text.Json.Serialization;

namespace OpenCodeGoMonitor.Core.Settings;

public sealed class AppSettings
{
    public const int DefaultRefreshSeconds = 60;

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
        RefreshSeconds = Math.Clamp(RefreshSeconds, 15, 900);
        Opacity = Math.Clamp(Opacity, 0.55, 1.0);
    }
}

