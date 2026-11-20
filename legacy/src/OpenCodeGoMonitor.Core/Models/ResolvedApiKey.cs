namespace OpenCodeGoMonitor.Core.Models;

public sealed record ResolvedApiKey(string Key, string Source)
{
    public override string ToString()
    {
        return $"ResolvedApiKey {{ Source = {Source}, Key = *** }}";
    }
}

