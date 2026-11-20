using OpenCodeGoMonitor.Core.Models;
using OpenCodeGoMonitor.Core.Settings;

namespace OpenCodeGoMonitor.Core.Services;

public static class ApiKeyResolver
{
    public static ResolvedApiKey? Resolve(SettingsStore store, AppSettings settings, bool ignoreStoredKey = false)
    {
        if (!ignoreStoredKey)
        {
            var stored = store.TryGetStoredApiKey(settings);
            if (LooksLikeApiKey(stored))
            {
                return new ResolvedApiKey(stored!, "已保存的设置");
            }
        }

        var environmentKey = Environment.GetEnvironmentVariable("OPENCODE_GO_API_KEY")?.Trim();
        if (LooksLikeApiKey(environmentKey))
        {
            return new ResolvedApiKey(environmentKey!, "环境变量");
        }

        var ccSwitchKey = CcSwitchCredentialReader.TryReadApiKey(out var source);
        if (LooksLikeApiKey(ccSwitchKey))
        {
            return new ResolvedApiKey(ccSwitchKey!, source ?? "CC Switch");
        }

        return null;
    }

    public static bool LooksLikeApiKey(string? key)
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

