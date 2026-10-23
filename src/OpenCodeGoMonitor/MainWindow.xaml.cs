using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Threading;
using OpenCodeGoMonitor.Controls;
using OpenCodeGoMonitor.Core.Formatting;
using OpenCodeGoMonitor.Core.Models;
using OpenCodeGoMonitor.Core.Services;
using OpenCodeGoMonitor.Core.Settings;
using Drawing = System.Drawing;
using Drawing2D = System.Drawing.Drawing2D;
using WinForms = System.Windows.Forms;
using Application = System.Windows.Application;
using Brush = System.Windows.Media.Brush;
using Button = System.Windows.Controls.Button;

namespace OpenCodeGoMonitor;

public partial class MainWindow : Window
{
    private const double ScreenMargin = 22;
    private const double MinWindowWidth = 330;
    private const double MaxWindowWidth = 640;
    private const double MinWindowHeight = 226;
    private const double MaxWindowHeight = 360;
    private const double ResizeBorder = 7;
    private const int GwlExStyle = -20;
    private const int WsExToolWindow = 0x00000080;
    private const int WmNcHitTest = 0x0084;
    private const int WmGetMinMaxInfo = 0x0024;
    private const int HtClient = 1;
    private const int HtLeft = 10;
    private const int HtRight = 11;
    private const int HtTop = 12;
    private const int HtTopLeft = 13;
    private const int HtTopRight = 14;
    private const int HtBottom = 15;
    private const int HtBottomLeft = 16;
    private const int HtBottomRight = 17;

    private readonly SettingsStore _settingsStore;
    private readonly AppSettings _settings;
    private readonly GoUsageClient _usageClient = new();
    private readonly DispatcherTimer _refreshTimer;
    private readonly DispatcherTimer _countdownTimer;
    private readonly DispatcherTimer _windowStateSaveTimer;

    private WinForms.NotifyIcon? _notifyIcon;
    private WinForms.ContextMenuStrip? _trayMenu;
    private Drawing.Icon? _trayIcon;
    private HwndSource? _windowSource;
    private GoUsageSnapshot? _snapshot;
    private bool _isRefreshing;
    private bool _allowClose;
    private bool _settingsPrompted;
    private bool _settingsOpen;
    private bool _windowStateReady;

    public bool IsTrayAvailable => _notifyIcon is not null;

    public MainWindow(SettingsStore settingsStore, AppSettings settings)
    {
        StartupTrace.Write("MainWindow 构造开始");
        InitializeComponent();
        StartupTrace.Write("InitializeComponent 完成");

        _settingsStore = settingsStore;
        _settings = settings;

        _refreshTimer = new DispatcherTimer();
        _refreshTimer.Tick += async (_, _) => await RefreshAsync();

        _countdownTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(30) };
        _countdownTimer.Tick += (_, _) => UpdateCountdowns();

        _windowStateSaveTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(450) };
        _windowStateSaveTimer.Tick += (_, _) =>
        {
            _windowStateSaveTimer.Stop();
            SaveWindowState();
        };
    }

    private Brush AccentBrush => (Brush)FindResource("AccentBrush");
    private Brush WarningBrush => (Brush)FindResource("WarningBrush");
    private Brush DangerBrush => (Brush)FindResource("DangerBrush");
    private Brush MutedBrush => (Brush)FindResource("TextMutedBrush");
    private Brush SecondaryBrush => (Brush)FindResource("TextSecondaryBrush");

    protected override void OnSourceInitialized(EventArgs e)
    {
        base.OnSourceInitialized(e);
        StartupTrace.Write("OnSourceInitialized");
        var handle = new WindowInteropHelper(this).Handle;
        var extendedStyle = GetWindowLong(handle, GwlExStyle);
        SetWindowLong(handle, GwlExStyle, extendedStyle | WsExToolWindow);

        _windowSource = HwndSource.FromHwnd(handle);
        _windowSource?.AddHook(OnWindowMessage);
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        StartupTrace.Write("OnLoaded 开始");
        ApplyWindowSettings();
        RestoreWindowPosition();
        _windowStateReady = true;
        StartupTrace.Write($"位置：{Left},{Top}");
        InitializeTrayIcon();
        StartupTrace.Write("托盘初始化完成");
        RestartRefreshTimer();
        _countdownTimer.Start();

        await RefreshAsync();
        StartupTrace.Write("首次刷新完成");

        if (!_settingsPrompted && ApiKeyResolver.Resolve(_settingsStore, _settings) is null)
        {
            _settingsPrompted = true;
            _ = Dispatcher.BeginInvoke(new Action(() => ShowSettingsWindow()));
        }
    }

    private void ApplyWindowSettings()
    {
        Opacity = _settings.Opacity;
        Topmost = _settings.Topmost;
    }

    private IntPtr OnWindowMessage(IntPtr hwnd, int message, IntPtr wParam, IntPtr lParam, ref bool handled)
    {
        if (message == WmGetMinMaxInfo)
        {
            ApplyWindowLimits(lParam);
            handled = true;
            return IntPtr.Zero;
        }

        if (message == WmNcHitTest)
        {
            var hit = HitTestResizeBorder(lParam);
            if (hit != HtClient)
            {
                handled = true;
                return new IntPtr(hit);
            }
        }

        return IntPtr.Zero;
    }

    private void ApplyWindowLimits(IntPtr lParam)
    {
        var dpi = VisualTreeHelper.GetDpi(this);
        var info = Marshal.PtrToStructure<MinMaxInfo>(lParam);
        info.MinTrackSize.X = (int)Math.Ceiling(MinWindowWidth * dpi.DpiScaleX);
        info.MinTrackSize.Y = (int)Math.Ceiling(MinWindowHeight * dpi.DpiScaleY);
        info.MaxTrackSize.X = (int)Math.Floor(MaxWindowWidth * dpi.DpiScaleX);
        info.MaxTrackSize.Y = (int)Math.Floor(MaxWindowHeight * dpi.DpiScaleY);
        Marshal.StructureToPtr(info, lParam, fDeleteOld: false);
    }

    private int HitTestResizeBorder(IntPtr lParam)
    {
        if (!GetWindowRect(new WindowInteropHelper(this).Handle, out var windowRect))
        {
            return HtClient;
        }

        var packedPoint = lParam.ToInt64();
        var screenX = unchecked((short)(packedPoint & 0xFFFF));
        var screenY = unchecked((short)((packedPoint >> 16) & 0xFFFF));
        var x = screenX - windowRect.Left;
        var y = screenY - windowRect.Top;
        var width = windowRect.Right - windowRect.Left;
        var height = windowRect.Bottom - windowRect.Top;

        var dpi = VisualTreeHelper.GetDpi(this);
        var borderX = Math.Max(4, (int)Math.Ceiling(ResizeBorder * dpi.DpiScaleX));
        var borderY = Math.Max(4, (int)Math.Ceiling(ResizeBorder * dpi.DpiScaleY));
        var left = x < borderX;
        var right = x >= width - borderX;
        var top = y < borderY;
        var bottom = y >= height - borderY;

        if (top)
        {
            return left ? HtTopLeft : right ? HtTopRight : HtTop;
        }

        if (bottom)
        {
            return left ? HtBottomLeft : right ? HtBottomRight : HtBottom;
        }

        if (left)
        {
            return HtLeft;
        }

        return right ? HtRight : HtClient;
    }

    private void RestartRefreshTimer()
    {
        _refreshTimer.Stop();
        _refreshTimer.Interval = TimeSpan.FromSeconds(Math.Clamp(
            _settings.RefreshSeconds,
            AppSettings.MinRefreshSeconds,
            AppSettings.MaxRefreshSeconds));
        _refreshTimer.Start();
    }

    private async Task RefreshAsync()
    {
        if (_isRefreshing)
        {
            return;
        }

        _isRefreshing = true;
        SetBusyState(true);

        try
        {
            var resolved = ApiKeyResolver.Resolve(_settingsStore, _settings);
            if (resolved is null)
            {
                ShowError("未找到 API Key，点击右上角设置。", null);
                return;
            }

            var snapshot = await _usageClient.GetStatusAsync(resolved.Key);
            _snapshot = snapshot;
            ApplySnapshot(snapshot);

            StatusDot.Fill = AccentBrush;
            FooterText.Foreground = SecondaryBrush;
            FooterText.Text = $"更新于 {snapshot.FetchedAt.ToLocalTime():HH:mm:ss} · {resolved.Source}";
            FooterText.ToolTip = $"数据来源：{resolved.Source}\n上次刷新：{snapshot.FetchedAt.ToLocalTime():yyyy-MM-dd HH:mm:ss}";
            RefreshButton.ToolTip = "立即刷新";
        }
        catch (GoUsageException exception)
        {
            ShowError(exception.Message, exception);
        }
        catch (Exception exception)
        {
            ShowError("读取额度失败，请稍后重试。", exception);
        }
        finally
        {
            _isRefreshing = false;
            SetBusyState(false);
        }
    }

    private void ApplySnapshot(GoUsageSnapshot snapshot)
    {
        PlanText.Text = snapshot.PlanName;
        ApplyWindow(snapshot.FiveHour, RollingPercentText, RollingResetText, RollingBar, "5 小时");
        ApplyWindow(snapshot.Week, WeekPercentText, WeekResetText, WeekBar, "本周");
        ApplyWindow(snapshot.Month, MonthPercentText, MonthResetText, MonthBar, "本月");
        UpdateCountdowns();
    }

    private void ApplyWindow(GoUsageWindow window, TextBlock percentText, TextBlock resetText, UsageBar bar, string label)
    {
        percentText.Text = UsageFormatting.PercentText(window.UsedPercent, window.UsedMicroCents > 0);
        resetText.Text = UsageFormatting.ResetText(window.ResetsAt, DateTimeOffset.Now);
        bar.Fraction = window.UsedFraction;
        bar.FillBrush = window.UsedPercent >= 90 ? DangerBrush : window.UsedPercent >= 70 ? WarningBrush : AccentBrush;

        var tooltip = $"{label}：已用 ${UsageFormatting.Money(window.UsedUsd)} / ${UsageFormatting.Money(window.LimitUsd)}\n剩余 ${UsageFormatting.Money(window.RemainingUsd)}";
        percentText.ToolTip = tooltip;
        resetText.ToolTip = tooltip;
        bar.ToolTip = tooltip;
    }

    private void UpdateCountdowns()
    {
        if (_snapshot is null)
        {
            return;
        }

        var now = DateTimeOffset.Now;
        RollingResetText.Text = UsageFormatting.ResetText(_snapshot.FiveHour.ResetsAt, now);
        WeekResetText.Text = UsageFormatting.ResetText(_snapshot.Week.ResetsAt, now);
        MonthResetText.Text = UsageFormatting.ResetText(_snapshot.Month.ResetsAt, now);
    }

    private void ShowError(string message, Exception? exception)
    {
        StatusDot.Fill = DangerBrush;
        FooterText.Foreground = DangerBrush;
        FooterText.Text = message;
        FooterText.ToolTip = exception?.ToString() ?? message;
    }

    private void SetBusyState(bool busy)
    {
        RefreshButton.IsEnabled = !busy;
        if (busy)
        {
            StatusDot.Fill = WarningBrush;
            var animation = new DoubleAnimation(0, 360, TimeSpan.FromMilliseconds(850))
            {
                RepeatBehavior = RepeatBehavior.Forever
            };
            RefreshRotate.BeginAnimation(RotateTransform.AngleProperty, animation);
        }
        else
        {
            RefreshRotate.BeginAnimation(RotateTransform.AngleProperty, null);
            RefreshRotate.Angle = 0;
        }
    }

    private void RestoreWindowPosition()
    {
        var width = ClampWindowDimension(_settings.WindowWidth, Width, MinWindowWidth, MaxWindowWidth);
        var height = ClampWindowDimension(_settings.WindowHeight, Height, MinWindowHeight, MaxWindowHeight);
        Width = width;
        Height = height;

        if (_settings.WindowLeft is double left && _settings.WindowTop is double top
            && double.IsFinite(left) && double.IsFinite(top))
        {
            var candidate = new Rect(left, top, width, height);
            var virtualScreen = new Rect(
                SystemParameters.VirtualScreenLeft,
                SystemParameters.VirtualScreenTop,
                SystemParameters.VirtualScreenWidth,
                SystemParameters.VirtualScreenHeight);

            if (virtualScreen.IntersectsWith(candidate))
            {
                Left = left;
                Top = top;
                return;
            }
        }

        MoveToBottomRight();
    }

    private static double ClampWindowDimension(double? value, double fallback, double minimum, double maximum)
    {
        return value is double dimension && double.IsFinite(dimension)
            ? Math.Clamp(dimension, minimum, maximum)
            : fallback;
    }

    private void MoveToBottomRight()
    {
        var workArea = SystemParameters.WorkArea;
        Left = workArea.Right - Width - ScreenMargin;
        Top = workArea.Bottom - Height - ScreenMargin;
    }

    private void ScheduleWindowStateSave()
    {
        if (!_windowStateReady)
        {
            return;
        }

        _windowStateSaveTimer.Stop();
        _windowStateSaveTimer.Start();
    }

    private void SaveWindowState()
    {
        if (!_windowStateReady || WindowState != WindowState.Normal)
        {
            return;
        }

        var width = ActualWidth > 0 ? ActualWidth : Width;
        var height = ActualHeight > 0 ? ActualHeight : Height;
        if (!double.IsFinite(Left) || !double.IsFinite(Top) || !double.IsFinite(width) || !double.IsFinite(height))
        {
            return;
        }

        _settings.WindowLeft = Left;
        _settings.WindowTop = Top;
        _settings.WindowWidth = width;
        _settings.WindowHeight = height;
        try
        {
            _settingsStore.Save(_settings);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException
            or System.Security.SecurityException)
        {
        }
    }

    private void OnWindowLocationChanged(object? sender, EventArgs e)
    {
        ScheduleWindowStateSave();
    }

    private void OnWindowSizeChanged(object sender, SizeChangedEventArgs e)
    {
        ScheduleWindowStateSave();
    }

    private void OnHeaderMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton != MouseButtonState.Pressed || IsInsideButton(e.OriginalSource as DependencyObject))
        {
            return;
        }

        try
        {
            DragMove();
            SaveWindowState();
        }
        catch (InvalidOperationException)
        {
        }

        e.Handled = true;
    }

    private static bool IsInsideButton(DependencyObject? source)
    {
        while (source is not null)
        {
            if (source is Button)
            {
                return true;
            }

            source = VisualTreeHelper.GetParent(source);
        }

        return false;
    }

    private async void OnRefreshClick(object sender, RoutedEventArgs e)
    {
        await RefreshAsync();
    }

    private void OnSettingsClick(object sender, RoutedEventArgs e)
    {
        ShowSettingsWindow();
    }

    private async void ShowSettingsWindow()
    {
        if (_settingsOpen)
        {
            return;
        }

        _settingsOpen = true;
        try
        {
            var dialog = new SettingsWindow(_settingsStore, _settings, _usageClient);
            if (IsVisible)
            {
                dialog.Owner = this;
                dialog.WindowStartupLocation = WindowStartupLocation.CenterOwner;
            }
            else
            {
                dialog.WindowStartupLocation = WindowStartupLocation.CenterScreen;
            }

            var saved = dialog.ShowDialog() == true;
            if (saved)
            {
                ApplyWindowSettings();
                RestartRefreshTimer();
                await RefreshAsync();
            }
        }
        finally
        {
            _settingsOpen = false;
        }
    }

    private void OnHideClick(object sender, RoutedEventArgs e)
    {
        TryHideToTray();
    }

    private void OnClosing(object? sender, CancelEventArgs e)
    {
        SaveWindowState();
        if (_allowClose)
        {
            return;
        }

        if (!IsTrayAvailable)
        {
            _allowClose = true;
            return;
        }

        e.Cancel = true;
        Hide();
    }

    public bool TryHideToTray()
    {
        if (!IsTrayAvailable)
        {
            StatusDot.Fill = WarningBrush;
            FooterText.Foreground = WarningBrush;
            FooterText.Text = "系统托盘不可用，窗口保持显示";
            return false;
        }

        SaveWindowState();
        Hide();
        return true;
    }

    private void OnClosed(object? sender, EventArgs e)
    {
        _refreshTimer.Stop();
        _countdownTimer.Stop();
        _windowStateSaveTimer.Stop();
        _windowSource?.RemoveHook(OnWindowMessage);
        _windowSource = null;
        DisposeTrayIcon();
        _usageClient.Dispose();
    }

    private void ToggleWindowVisibility()
    {
        if (IsVisible)
        {
            SaveWindowState();
            Hide();
            return;
        }

        RestoreWindowPosition();
        Show();
        Activate();
    }

    private void InitializeTrayIcon()
    {
        try
        {
            _trayIcon = CreateTrayIcon();
            _trayMenu = new WinForms.ContextMenuStrip
            {
                ShowImageMargin = false
            };

            var toggleItem = new WinForms.ToolStripMenuItem("显示 / 隐藏");
            toggleItem.Click += (_, _) => ToggleWindowVisibility();
            _trayMenu.Items.Add(toggleItem);

            var refreshItem = new WinForms.ToolStripMenuItem("立即刷新");
            refreshItem.Click += async (_, _) => await RefreshAsync();
            _trayMenu.Items.Add(refreshItem);

            var settingsItem = new WinForms.ToolStripMenuItem("设置…");
            settingsItem.Click += (_, _) => ShowSettingsWindow();
            _trayMenu.Items.Add(settingsItem);

            _trayMenu.Items.Add(new WinForms.ToolStripSeparator());

            var exitItem = new WinForms.ToolStripMenuItem("退出");
            exitItem.Click += (_, _) => ExitApplication();
            _trayMenu.Items.Add(exitItem);

            _notifyIcon = new WinForms.NotifyIcon
            {
                Icon = _trayIcon,
                Text = "OpenCode Go 额度监视器",
                ContextMenuStrip = _trayMenu,
                Visible = true
            };
            _notifyIcon.MouseDoubleClick += (_, _) => ToggleWindowVisibility();
        }
        catch (Exception)
        {
            DisposeTrayIcon();
        }
    }

    private static Drawing.Icon CreateTrayIcon()
    {
        using var bitmap = new Drawing.Bitmap(32, 32);
        using (var graphics = Drawing.Graphics.FromImage(bitmap))
        {
            graphics.SmoothingMode = Drawing2D.SmoothingMode.AntiAlias;
            graphics.Clear(Drawing.Color.Transparent);

            using var background = new Drawing.SolidBrush(Drawing.Color.FromArgb(255, 27, 27, 29));
            graphics.FillEllipse(background, 1, 1, 30, 30);

            using var pen = new Drawing.Pen(Drawing.Color.FromArgb(255, 123, 227, 164), 3.2f)
            {
                StartCap = Drawing2D.LineCap.Round,
                EndCap = Drawing2D.LineCap.Round
            };
            graphics.DrawArc(pen, 7, 7, 18, 18, -65, 245);

            using var dot = new Drawing.SolidBrush(Drawing.Color.FromArgb(255, 123, 227, 164));
            graphics.FillEllipse(dot, 20, 19, 5, 5);
        }

        var handle = bitmap.GetHicon();
        try
        {
            using var temporary = Drawing.Icon.FromHandle(handle);
            return (Drawing.Icon)temporary.Clone();
        }
        finally
        {
            DestroyIcon(handle);
        }
    }

    private void ExitApplication()
    {
        SaveWindowState();
        _allowClose = true;
        DisposeTrayIcon();
        Application.Current.Shutdown();
    }

    private void DisposeTrayIcon()
    {
        if (_notifyIcon is not null)
        {
            _notifyIcon.Visible = false;
            _notifyIcon.Dispose();
            _notifyIcon = null;
        }

        _trayMenu?.Dispose();
        _trayMenu = null;
        _trayIcon?.Dispose();
        _trayIcon = null;
    }

    [DllImport("user32.dll")]
    private static extern int GetWindowLong(IntPtr windowHandle, int index);

    [DllImport("user32.dll")]
    private static extern int SetWindowLong(IntPtr windowHandle, int index, int newStyle);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GetWindowRect(IntPtr windowHandle, out NativeRect rectangle);

    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool DestroyIcon(IntPtr handle);

    [StructLayout(LayoutKind.Sequential)]
    private struct NativePoint
    {
        public int X;
        public int Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MinMaxInfo
    {
        public NativePoint Reserved;
        public NativePoint MaxSize;
        public NativePoint MaxPosition;
        public NativePoint MinTrackSize;
        public NativePoint MaxTrackSize;
    }
}

