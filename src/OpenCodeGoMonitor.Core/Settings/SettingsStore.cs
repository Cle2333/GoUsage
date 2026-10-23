using System.Text;
using System.Text.Json;

namespace OpenCodeGoMonitor.Core.Settings;

public sealed class SettingsStore
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    public SettingsStore(string? directory = null)
    {
        DirectoryPath = directory ?? Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "OpenCodeGoMonitor");
        FilePath = Path.Combine(DirectoryPath, "settings.json");
    }

    public string DirectoryPath { get; }

    public string FilePath { get; }

    public AppSettings Load()
    {
        try
        {
            if (!File.Exists(FilePath))
            {
                return new AppSettings();
            }

            var json = File.ReadAllText(FilePath, Encoding.UTF8);
            var settings = JsonSerializer.Deserialize<AppSettings>(json, JsonOptions) ?? new AppSettings();
            settings.Normalize();
            return settings;
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or JsonException)
        {
            return new AppSettings();
        }
    }

    public void Save(AppSettings settings)
    {
        settings.Normalize();
        Directory.CreateDirectory(DirectoryPath);

        var json = JsonSerializer.Serialize(settings, JsonOptions);
        var tempPath = FilePath + ".tmp";
        File.WriteAllText(tempPath, json, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));
        File.Move(tempPath, FilePath, overwrite: true);
    }

    public string? TryGetStoredApiKey(AppSettings settings)
    {
        var key = DpapiSecretProtector.TryUnprotect(settings.ProtectedApiKey)?.Trim();
        return string.IsNullOrWhiteSpace(key) ? null : key;
    }

    public void SetStoredApiKey(AppSettings settings, string? apiKey)
    {
        settings.ProtectedApiKey = string.IsNullOrWhiteSpace(apiKey)
            ? null
            : DpapiSecretProtector.Protect(apiKey.Trim());
    }
}

