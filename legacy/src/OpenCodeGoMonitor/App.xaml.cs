using System.Threading;
using System.Windows;
using OpenCodeGoMonitor.Core.Services;
using OpenCodeGoMonitor.Core.Settings;
using Application = System.Windows.Application;
using MessageBox = System.Windows.MessageBox;

namespace OpenCodeGoMonitor;

public partial class App : Application
{
    private Mutex? _singleInstanceMutex;

    protected override void OnStartup(StartupEventArgs e)
    {
        base.OnStartup(e);
        StartupTrace.Write("OnStartup 开始");

        _singleInstanceMutex = new Mutex(initiallyOwned: true, "Local\\OpenCodeGoMonitor", out var createdNew);
        StartupTrace.Write($"单实例检查：createdNew={createdNew}");
        if (!createdNew)
        {
            MessageBox.Show(
                "OpenCode Go 监视器已经在运行，请查看桌面右下角或系统托盘。",
                "OpenCode Go",
                MessageBoxButton.OK,
                MessageBoxImage.Information);
            Shutdown();
            return;
        }

        var settingsStore = new SettingsStore();
        var settings = settingsStore.Load();
        StartupTrace.Write("设置读取完成");
        var window = new MainWindow(settingsStore, settings);
        StartupTrace.Write("MainWindow 构造完成");
        MainWindow = window;
        window.Show();
        StartupTrace.Write("Window.Show 返回");

        if (settingsStore.LastLoadError is not null)
        {
            var backup = settingsStore.LastLoadBackupPath is { } path
                ? $"原设置文件已备份到：\n{path}"
                : "原设置文件未能备份。";
            MessageBox.Show(
                window,
                $"设置文件读取失败，已使用默认设置。\n{backup}",
                "OpenCode Go",
                MessageBoxButton.OK,
                MessageBoxImage.Warning);
        }

        if (e.Args.Any(argument => string.Equals(argument, "--minimized", StringComparison.OrdinalIgnoreCase)))
        {
            window.TryHideToTray();
        }
    }

    protected override void OnExit(ExitEventArgs e)
    {
        if (_singleInstanceMutex is not null)
        {
            try
            {
                _singleInstanceMutex.ReleaseMutex();
            }
            catch (ApplicationException)
            {
            }

            _singleInstanceMutex.Dispose();
        }

        base.OnExit(e);
    }
}

