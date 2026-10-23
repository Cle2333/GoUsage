using Microsoft.Win32;

namespace OpenCodeGoMonitor.Core.Services;

public static class StartupRegistration
{
    private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string ValueName = "OpenCodeGoMonitor";

    public static bool IsEnabled()
    {
        using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: false);
        return key?.GetValue(ValueName) is string value && !string.IsNullOrWhiteSpace(value);
    }

    public static void SetEnabled(bool enabled)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunKeyPath, writable: true)
            ?? throw new InvalidOperationException("无法打开开机启动注册表项。");

        if (enabled)
        {
            var executable = ResolveExecutablePath();
            key.SetValue(ValueName, $"\"{executable}\" --minimized", RegistryValueKind.String);
        }
        else
        {
            key.DeleteValue(ValueName, throwOnMissingValue: false);
        }
    }

    private static string ResolveExecutablePath()
    {
        var executable = Environment.ProcessPath;
        if (!string.IsNullOrWhiteSpace(executable)
            && !string.Equals(Path.GetFileName(executable), "dotnet.exe", StringComparison.OrdinalIgnoreCase))
        {
            return executable;
        }

        var candidate = Path.Combine(AppContext.BaseDirectory, "OpenCodeGoMonitor.exe");
        if (File.Exists(candidate))
        {
            return candidate;
        }

        if (!string.IsNullOrWhiteSpace(executable))
        {
            return executable;
        }

        throw new InvalidOperationException("无法确定程序路径。");
    }
}

