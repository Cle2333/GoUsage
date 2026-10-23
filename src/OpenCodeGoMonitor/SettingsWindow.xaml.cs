using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Input;
using System.Windows.Media;
using OpenCodeGoMonitor.Core.Formatting;
using OpenCodeGoMonitor.Core.Models;
using OpenCodeGoMonitor.Core.Services;
using OpenCodeGoMonitor.Core.Settings;
using Brush = System.Windows.Media.Brush;

namespace OpenCodeGoMonitor;

public partial class SettingsWindow : Window
{
    private readonly SettingsStore _settingsStore;
    private readonly AppSettings _settings;
    private readonly GoUsageClient _usageClient;
    private bool _updatingSliders;

    public SettingsWindow(SettingsStore settingsStore, AppSettings settings, GoUsageClient usageClient)
    {
        InitializeComponent();
        _settingsStore = settingsStore;
        _settings = settings;
        _usageClient = usageClient;

        _updatingSliders = true;
        RefreshSlider.Value = Math.Clamp(settings.RefreshSeconds, 15, 300);
        OpacitySlider.Value = Math.Clamp(settings.Opacity * 100d, 60d, 100d);
        _updatingSliders = false;

        TopmostCheckBox.IsChecked = settings.Topmost;
        try
        {
            StartupCheckBox.IsChecked = StartupRegistration.IsEnabled();
        }
        catch (Exception exception) when (exception is UnauthorizedAccessException or System.Security.SecurityException)
        {
            StartupCheckBox.IsChecked = settings.LaunchAtStartup;
        }

        UpdateRefreshText();
        UpdateOpacityText();
        UpdateDetectedSourceText();
    }

    private Brush SecondaryBrush => (Brush)FindResource("TextSecondaryBrush");
    private Brush AccentBrush => (Brush)FindResource("AccentBrush");
    private Brush DangerBrush => (Brush)FindResource("DangerBrush");

    private void UpdateDetectedSourceText()
    {
        if (!string.IsNullOrWhiteSpace(ApiKeyBox.Password))
        {
            SourceText.Text = "将使用手动输入的 Key，保存时验证";
            SourceText.Foreground = AccentBrush;
            return;
        }

        var resolved = ApiKeyResolver.Resolve(_settingsStore, _settings);
        if (resolved is null)
        {
            SourceText.Text = "未找到本机 Key，可在上方粘贴";
            SourceText.Foreground = DangerBrush;
            return;
        }

        SourceText.Text = $"自动读取：{resolved.Source}";
        SourceText.Foreground = SecondaryBrush;
    }

    private void OnApiKeyChanged(object sender, RoutedEventArgs e)
    {
        UpdateDetectedSourceText();
    }

    private void OnDetectKeyClick(object sender, RoutedEventArgs e)
    {
        var resolved = ApiKeyResolver.Resolve(_settingsStore, _settings);
        if (resolved is null)
        {
            SetMessage("没有找到可用的 Key。请在上方手动粘贴 OpenCode API Key。", isError: true);
            UpdateDetectedSourceText();
            return;
        }

        SetMessage($"已检测到 {resolved.Source} 中的 Key，保存时会再次验证。", isError: false);
        UpdateDetectedSourceText();
    }

    private void OnRefreshSliderChanged(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (_updatingSliders)
        {
            return;
        }

        var rounded = Math.Round(e.NewValue / 15d, MidpointRounding.AwayFromZero) * 15d;
        if (Math.Abs(RefreshSlider.Value - rounded) > 0.01)
        {
            _updatingSliders = true;
            RefreshSlider.Value = rounded;
            _updatingSliders = false;
        }

        UpdateRefreshText();
    }

    private void OnOpacitySliderChanged(object sender, RoutedPropertyChangedEventArgs<double> e)
    {
        if (_updatingSliders)
        {
            return;
        }

        UpdateOpacityText();
    }

    private void UpdateRefreshText()
    {
        RefreshValueText.Text = $"{Math.Round(RefreshSlider.Value)} 秒";
    }

    private void UpdateOpacityText()
    {
        OpacityValueText.Text = $"{Math.Round(OpacitySlider.Value)}%";
    }

    private async void OnSaveClick(object sender, RoutedEventArgs e)
    {
        var typedKey = ApiKeyBox.Password.Trim();
        string? key = typedKey;
        string? source = null;

        if (string.IsNullOrWhiteSpace(key))
        {
            var resolved = ApiKeyResolver.Resolve(_settingsStore, _settings);
            key = resolved?.Key;
            source = resolved?.Source;
        }

        if (string.IsNullOrWhiteSpace(key))
        {
            SetMessage("未找到 API Key。请粘贴一个 OpenCode API Key 后再保存。", isError: true);
            return;
        }

        SetBusy(true);
        SetMessage("正在验证 Key 并读取额度…", isError: false);

        try
        {
            var snapshot = await _usageClient.GetStatusAsync(key);
            var startupEnabled = StartupCheckBox.IsChecked == true;

            if (startupEnabled != StartupRegistration.IsEnabled())
            {
                StartupRegistration.SetEnabled(startupEnabled);
            }

            _settingsStore.SetStoredApiKey(_settings, typedKey.Length == 0 ? null : typedKey);
            _settings.RefreshSeconds = (int)Math.Round(RefreshSlider.Value);
            _settings.Opacity = OpacitySlider.Value / 100d;
            _settings.Topmost = TopmostCheckBox.IsChecked == true;
            _settings.LaunchAtStartup = startupEnabled;
            _settingsStore.Save(_settings);

            SetMessage(
                $"验证成功：{snapshot.PlanName}，5 小时 {UsageFormatting.PercentText(snapshot.FiveHour.UsedPercent, snapshot.FiveHour.UsedMicroCents > 0)}。"
                + (source is null ? "已保存手动 Key。" : $"继续使用 {source}。"),
                isError: false);

            DialogResult = true;
        }
        catch (GoUsageException exception)
        {
            SetMessage(exception.Message, isError: true);
            SetBusy(false);
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException
            or System.Security.SecurityException or InvalidOperationException)
        {
            SetMessage($"保存设置失败：{exception.Message}", isError: true);
            SetBusy(false);
        }
    }

    private void SetBusy(bool busy)
    {
        SaveButton.IsEnabled = !busy;
        SaveButton.Content = busy ? "验证中…" : "测试并保存";
        CancelButton.IsEnabled = !busy;
    }

    private void SetMessage(string message, bool isError)
    {
        MessageText.Text = message;
        MessageText.Foreground = isError ? DangerBrush : SecondaryBrush;
    }

    private void OnOpenConsoleClick(object sender, RoutedEventArgs e)
    {
        try
        {
            Process.Start(new ProcessStartInfo("https://opencode.ai/console")
            {
                UseShellExecute = true
            });
        }
        catch (Exception exception) when (exception is InvalidOperationException or System.ComponentModel.Win32Exception)
        {
            SetMessage($"无法打开浏览器：{exception.Message}", isError: true);
        }
    }

    private void OnCancelClick(object sender, RoutedEventArgs e)
    {
        DialogResult = false;
    }

    private void OnHeaderMouseLeftButtonDown(object sender, MouseButtonEventArgs e)
    {
        if (e.LeftButton == MouseButtonState.Pressed)
        {
            try
            {
                DragMove();
            }
            catch (InvalidOperationException)
            {
            }
        }
    }
}

