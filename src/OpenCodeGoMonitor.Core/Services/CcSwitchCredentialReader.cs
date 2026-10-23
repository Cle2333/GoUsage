using System.Text.Json;

namespace OpenCodeGoMonitor.Core.Services;

public static class CcSwitchCredentialReader
{
    public static string? TryReadApiKey(out string? source, string? databasePath = null)
    {
        source = null;

        try
        {
            var path = databasePath ?? Path.Combine(ResolveHomeDirectory(), ".cc-switch", "cc-switch.db");

            if (!File.Exists(path))
            {
                return null;
            }

            const string sql = """
                select settings_config
                from providers
                where app_type in ('codex', 'opencode')
                  and settings_config like '%opencode.ai%'
                order by is_current desc, sort_index asc, created_at desc
                limit 20
                """;

            foreach (var settingsConfig in WinsqliteReader.QueryFirstColumn(path, sql))
            {
                if (string.IsNullOrWhiteSpace(settingsConfig)
                    || settingsConfig.IndexOf("opencode.ai", StringComparison.OrdinalIgnoreCase) < 0)
                {
                    continue;
                }

                using var document = JsonDocument.Parse(settingsConfig);
                var root = document.RootElement;
                var key = ReadKey(root);
                if (!LooksLikeApiKey(key))
                {
                    continue;
                }

                source = "CC Switch";
                return key;
            }
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or JsonException
            or DllNotFoundException or BadImageFormatException)
        {
            source = null;
        }

        return null;
    }

    private static string ResolveHomeDirectory()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        if (!string.IsNullOrWhiteSpace(home))
        {
            return home;
        }

        home = Environment.GetEnvironmentVariable("USERPROFILE");
        return string.IsNullOrWhiteSpace(home) ? Environment.CurrentDirectory : home;
    }

    private static string? ReadKey(JsonElement root)
    {
        if (root.TryGetProperty("auth", out var auth)
            && auth.ValueKind == JsonValueKind.Object
            && TryGetString(auth, "OPENAI_API_KEY", out var authKey))
        {
            return authKey;
        }

        if (root.TryGetProperty("options", out var options)
            && options.ValueKind == JsonValueKind.Object
            && TryGetString(options, "apiKey", out var optionKey))
        {
            return optionKey;
        }

        if (TryGetString(root, "apiKey", out var rootKey))
        {
            return rootKey;
        }

        return null;
    }

    private static bool TryGetString(JsonElement element, string propertyName, out string? value)
    {
        value = null;
        if (!element.TryGetProperty(propertyName, out var property) || property.ValueKind != JsonValueKind.String)
        {
            return false;
        }

        value = property.GetString();
        return true;
    }

    private static bool LooksLikeApiKey(string? key)
    {
        if (string.IsNullOrWhiteSpace(key))
        {
            return false;
        }

        var trimmed = key.Trim();
        return trimmed.Length is >= 16 and <= 512
            && trimmed.All(character => !char.IsWhiteSpace(character) && !char.IsControl(character));
    }
}

