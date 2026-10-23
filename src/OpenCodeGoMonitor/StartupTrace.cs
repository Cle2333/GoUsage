using System.IO;

namespace OpenCodeGoMonitor;

internal static class StartupTrace
{
    private static readonly object WriteLock = new();

    private static readonly bool Enabled =
        string.Equals(Environment.GetEnvironmentVariable("OPENCODEGO_MONITOR_TRACE"), "1", StringComparison.Ordinal);

    private static readonly string FilePath = Path.Combine(Path.GetTempPath(), "opencodego-monitor-startup.log");

    public static void Write(string message)
    {
        if (!Enabled)
        {
            return;
        }

        try
        {
            lock (WriteLock)
            {
                File.AppendAllText(FilePath, $"{DateTime.Now:HH:mm:ss.fff} {message}{Environment.NewLine}");
            }
        }
        catch (Exception)
        {
        }
    }
}

