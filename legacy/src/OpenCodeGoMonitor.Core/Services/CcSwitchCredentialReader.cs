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

            const string orderedSql = """
                select settings_config
                from providers
                where app_type in ('codex', 'opencode')
                  and settings_config like '%opencode.ai%'
                order by is_current desc, sort_index asc, created_at desc
                limit 20
                """;

            const string fallbackSql = """
                select settings_config
                from providers
                where app_type in ('codex', 'opencode')
                  and settings_config like '%opencode.ai%'
                limit 20
                """;

            var rows = WinsqliteReader.QueryFirstColumn(path, orderedSql);
            if (rows.Count == 0)
            {
                rows = WinsqliteReader.QueryFirstColumn(path, fallbackSql);
            }

            foreach (var settingsConfig in rows)
            {
                if (string.IsNullOrWhiteSpace(settingsConfig)
                    || settingsConfig.IndexOf("opencode.ai", StringComparison.OrdinalIgnoreCase) < 0)
                {
                    continue;
                }

                try
                {
                    using var document = JsonDocument.Parse(settingsConfig);
                    var key = ReadKey(document.RootElement);
                    if (!ApiKeyResolver.LooksLikeApiKey(key))
                    {
                        continue;
                    }

                    source = "CC Switch";
                    return key;
                }
                catch (JsonException)
                {
                }
            }
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException or JsonException
            or DllNotFoundException or BadImageFormatException or EntryPointNotFoundException
            or System.Runtime.InteropServices.SEHException or ArgumentException or NotSupportedException
            or InvalidOperationException)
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

}

