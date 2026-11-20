using System.Globalization;
using System.Net;
using System.Text;
using OpenCodeGoMonitor.Core.Formatting;
using OpenCodeGoMonitor.Core.Models;
using OpenCodeGoMonitor.Core.Services;
using OpenCodeGoMonitor.Core.Settings;

namespace OpenCodeGoMonitor.Tests;

internal static class Program
{
    private const string SampleJson = """
        {
          "subscriberUserId": "user_test",
          "product": "go",
          "renewalProduct": "go",
          "paymentMethodKind": "alipay",
          "access": {
            "startsAt": "2026-09-29T14:16:33.000Z",
            "endsAt": "2026-10-29T14:16:33.000Z",
            "cancelAtPeriodEnd": false,
            "meters": {
              "fiveHour": {
                "startsAt": "2026-10-23T04:31:28.000Z",
                "resetsAt": "2026-10-23T09:31:28.000Z",
                "limitMicroCents": "1200000000",
                "usedMicroCents": "88874915"
              },
              "week": {
                "startsAt": "2026-10-19T00:00:00.000Z",
                "resetsAt": "2026-10-26T00:00:00.000Z",
                "limitMicroCents": "3000000000",
                "usedMicroCents": "595571264"
              },
              "month": {
                "resetsAt": "2026-10-29T14:16:33.000Z",
                "limitMicroCents": "6000000000",
                "usedMicroCents": "2138147456"
              }
            }
          }
        }
        """;

    private static int _passed;
    private static int _skipped;
    private static int _failed;

    private static async Task<int> Main()
    {
        Console.WriteLine(
            $"环境：用户={Environment.UserName}，UserProfile={Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)}，"
            + $"USERPROFILE={Environment.GetEnvironmentVariable("USERPROFILE")}");

        await RunTest("解析真实结构的 Go 额度响应", TestParser);
        await RunTest("解析异常响应不泄漏原始异常", TestParserErrors);
        await RunTest("百分比向下取整", TestPercentFormatting);
        await RunTest("重置倒计时格式化", TestResetFormatting);
        await RunTest("API Key 格式校验边界", TestKeyValidation);
        await RunTest("设置数值边界统一", TestSettingsBounds);
        await RunTest("额度比例极端值不溢出", TestExtremeFraction);
        await RunTest("清空 Key 不会误删已保存值", TestStoredKeyPreservation);
        await RunTest("设置文件损坏时备份原文件", TestCorruptSettingsBackup);
        await RunTest("设置文件与 Key 加密往返", TestSettingsRoundtrip);
        await RunTest("CC Switch Key 自动发现", TestCcSwitchDiscovery);
        await RunTest("HTTP 状态码与网络异常映射", TestHttpErrorMapping);

        if (string.Equals(Environment.GetEnvironmentVariable("OPENCODE_GO_LIVE_TEST"), "1", StringComparison.Ordinal))
        {
            await RunTest("真实接口联调", TestLiveApi);
        }

        Console.WriteLine();
        Console.WriteLine($"测试完成：{_passed} 通过，{_skipped} 跳过，{_failed} 失败。");
        return _failed == 0 ? 0 : 1;
    }

    private static async Task RunTest(string name, Func<Task> test)
    {
        try
        {
            await test();
            _passed++;
            Console.WriteLine($"通过  {name}");
        }
        catch (SkipException exception)
        {
            _skipped++;
            Console.WriteLine($"跳过  {name}");
            Console.WriteLine($"      {exception.Message}");
        }
        catch (Exception exception)
        {
            _failed++;
            Console.WriteLine($"失败  {name}");
            Console.WriteLine($"      {exception.GetType().Name}: {exception.Message}");
        }
    }

    private static Task TestParser()
    {
        var fetchedAt = new DateTimeOffset(2026, 10, 23, 5, 30, 0, TimeSpan.Zero);
        var snapshot = GoStatusParser.Parse(SampleJson, fetchedAt);

        Equal("go", snapshot.Product, "product");
        Equal("Go", snapshot.PlanName, "plan");
        Equal("alipay", snapshot.PaymentMethodKind, "payment method");
        Equal(12m, snapshot.FiveHour.LimitUsd, "5 小时额度美元");
        Near(0.88874915m, snapshot.FiveHour.UsedUsd, 0.00000001m, "5 小时已用美元");
        Equal(7, snapshot.FiveHour.DisplayPercent, "5 小时百分比");
        Equal(19, snapshot.Week.DisplayPercent, "周百分比");
        Equal(35, snapshot.Month.DisplayPercent, "月百分比");
        Near(0.0740624291, snapshot.FiveHour.UsedFraction, 0.00001, "进度比例");
        Equal(
            DateTimeOffset.Parse("2026-10-23T09:31:28Z", CultureInfo.InvariantCulture, DateTimeStyles.AdjustToUniversal),
            snapshot.FiveHour.ResetsAt,
            "重置时间");
        return Task.CompletedTask;
    }

    private static Task TestParserErrors()
    {
        ExpectError(GoUsageErrorKind.Protocol, string.Empty, "空响应");
        ExpectError(GoUsageErrorKind.Protocol, "{", "非法 JSON");
        ExpectError(GoUsageErrorKind.NotSubscribed, """{"product":"go"}""", "缺少 access");
        ExpectError(GoUsageErrorKind.Protocol, """{"access":{}}""", "缺少 meters");
        ExpectError(GoUsageErrorKind.Protocol, BuildMeterJson(limit: "\"0\""), "额度为 0");
        ExpectError(GoUsageErrorKind.Protocol, BuildMeterJson(used: "\"-1\""), "已用为负");
        ExpectError(
            GoUsageErrorKind.Protocol,
            BuildMeterJson(limit: "\"999999999999999999999999999999999999999999\""),
            "金额超出 decimal 范围");
        ExpectError(GoUsageErrorKind.Protocol, BuildMeterJson(limit: "{}"), "金额类型错误");
        ExpectError(GoUsageErrorKind.Protocol, BuildMeterJson(limit: "\"abc\""), "金额不是数字");
        return Task.CompletedTask;
    }

    private static string BuildMeterJson(string limit = "\"1200000000\"", string used = "\"88874915\"")
    {
        return $$"""
            {
              "product": "go",
              "access": {
                "meters": {
                  "fiveHour": { "limitMicroCents": {{limit}}, "usedMicroCents": {{used}} },
                  "week": { "limitMicroCents": "3000000000", "usedMicroCents": "0" },
                  "month": { "limitMicroCents": "6000000000", "usedMicroCents": "0" }
                }
              }
            }
            """;
    }

    private static void ExpectError(GoUsageErrorKind expected, string json, string name)
    {
        try
        {
            GoStatusParser.Parse(json, DateTimeOffset.UtcNow);
            throw new InvalidOperationException($"断言失败：{name}，预期抛出 GoUsageException");
        }
        catch (GoUsageException exception)
        {
            Equal(expected, exception.Kind, name);
        }
    }

    private static Task TestPercentFormatting()
    {
        Equal("已用 19%", UsageFormatting.PercentText(19.852d, true), "19.852 向下取整");
        Equal("已用 0%", UsageFormatting.PercentText(0d, false), "零使用");
        Equal("已用 <1%", UsageFormatting.PercentText(0.7d, true), "不足 1%");
        Equal("已用 100%", UsageFormatting.PercentText(125d, true), "封顶");
        return Task.CompletedTask;
    }

    private static Task TestResetFormatting()
    {
        var now = new DateTimeOffset(2026, 10, 23, 5, 30, 0, TimeSpan.Zero);
        Equal(
            "4 小时 1 分钟后重置",
            UsageFormatting.ResetText(new DateTimeOffset(2026, 10, 23, 9, 31, 0, TimeSpan.Zero), now),
            "小时窗口");
        Equal(
            "2 天 18 小时后重置",
            UsageFormatting.ResetText(new DateTimeOffset(2026, 10, 26, 0, 0, 0, TimeSpan.Zero), now),
            "天窗口");
        Equal(
            "42 分钟后重置",
            UsageFormatting.ResetText(now.AddMinutes(42), now),
            "分钟窗口");
        Equal(
            "不到 1 分钟后重置",
            UsageFormatting.ResetText(now.AddSeconds(30), now),
            "秒窗口");
        Equal(
            "即将重置",
            UsageFormatting.ResetText(now.AddSeconds(-1), now),
            "已过期");
        Equal("重置时间未知", UsageFormatting.ResetText(null, now), "缺少重置时间");
        Equal("2 天后重置", UsageFormatting.ResetText(now.AddDays(2), now), "整天省略小时");
        Equal("4 小时后重置", UsageFormatting.ResetText(now.AddHours(4), now), "整小时省略分钟");
        Equal("12.35", UsageFormatting.Money(12.345m), "金额格式");
        return Task.CompletedTask;
    }

    private static Task TestSettingsRoundtrip()
    {
        var directory = Path.Combine(Path.GetTempPath(), "OpenCodeGoMonitor.Tests", Guid.NewGuid().ToString("N"));
        try
        {
            var store = new SettingsStore(directory);
            var settings = new AppSettings
            {
                RefreshSeconds = 60,
                Opacity = 0.88,
                Topmost = false,
                WindowWidth = 428,
                WindowHeight = 312
            };
            try
            {
                store.SetStoredApiKey(settings, "oc_sk_unit_test_1234567890");
            }
            catch (System.ComponentModel.Win32Exception exception)
            {
                throw new SkipException($"当前账户无法使用 DPAPI：{exception.Message}");
            }

            store.Save(settings);

            var onDisk = File.ReadAllText(store.FilePath, Encoding.UTF8);
            True(!onDisk.Contains("oc_sk_unit_test_1234567890", StringComparison.Ordinal), "落盘文件不能包含明文 Key");

            var loaded = store.Load();
            Equal(60, loaded.RefreshSeconds, "刷新间隔");
            Near(0.88, loaded.Opacity, 0.0001, "不透明度");
            Equal(false, loaded.Topmost, "置顶");
            Equal(428d, loaded.WindowWidth, "窗口宽度");
            Equal(312d, loaded.WindowHeight, "窗口高度");
            Equal("oc_sk_unit_test_1234567890", store.TryGetStoredApiKey(loaded), "Key 解密");
            True(loaded.ProtectedApiKey != "oc_sk_unit_test_1234567890", "Key 不能明文写入设置");
        }
        finally
        {
            TryDeleteDirectory(directory);
        }

        return Task.CompletedTask;
    }

    private static Task TestCcSwitchDiscovery()
    {
        var key = CcSwitchCredentialReader.TryReadApiKey(out var source);
        if (key is null)
        {
            throw new SkipException("本机没有可读取的 CC Switch OpenCode Key");
        }

        True(ApiKeyResolver.LooksLikeApiKey(key), "发现格式有效的 Key");
        True(!string.IsNullOrWhiteSpace(source), "发现来源");
        Console.WriteLine($"      来源：{source}");
        return Task.CompletedTask;
    }

    private static async Task TestLiveApi()
    {
        var tempDirectory = Path.Combine(Path.GetTempPath(), "OpenCodeGoMonitor.LiveTest", Guid.NewGuid().ToString("N"));
        try
        {
            var resolved = ApiKeyResolver.Resolve(new SettingsStore(tempDirectory), new AppSettings());
            if (resolved is null)
            {
                throw new InvalidOperationException("没有找到可用的 API Key。");
            }

            using var client = new GoUsageClient();
            var snapshot = await client.GetStatusAsync(resolved.Key);
            Console.WriteLine(
                $"      {snapshot.PlanName}：5 小时 {snapshot.FiveHour.DisplayPercent}%，"
                + $"本周 {snapshot.Week.DisplayPercent}%，本月 {snapshot.Month.DisplayPercent}%");
            AssertWindowInvariants(snapshot.FiveHour, "5 小时");
            AssertWindowInvariants(snapshot.Week, "本周");
            AssertWindowInvariants(snapshot.Month, "本月");
            True(snapshot.FiveHour.ResetsAt is { } fiveHourReset && fiveHourReset > DateTimeOffset.UtcNow,
                "5 小时重置时间应在未来");
        }
        finally
        {
            TryDeleteDirectory(tempDirectory);
        }
    }

    private static Task TestKeyValidation()
    {
        True(!ApiKeyResolver.LooksLikeApiKey(null), "null 无效");
        True(!ApiKeyResolver.LooksLikeApiKey(string.Empty), "空串无效");
        True(!ApiKeyResolver.LooksLikeApiKey("                "), "全空格无效");
        True(!ApiKeyResolver.LooksLikeApiKey(new string('a', 15)), "15 字符无效");
        True(ApiKeyResolver.LooksLikeApiKey(new string('a', 16)), "16 字符有效");
        True(ApiKeyResolver.LooksLikeApiKey(new string('a', 512)), "512 字符有效");
        True(!ApiKeyResolver.LooksLikeApiKey(new string('a', 513)), "513 字符无效");
        True(!ApiKeyResolver.LooksLikeApiKey("oc_sk_valid_key_with space"), "含空格无效");
        True(!ApiKeyResolver.LooksLikeApiKey("oc_sk_valid_key_with\ttab"), "含制表符无效");
        True(!ApiKeyResolver.LooksLikeApiKey("oc_sk_valid_key_with\nnewline"), "含换行无效");
        True(
            !new ResolvedApiKey("oc_sk_secret_value_1234567890", "测试").ToString().Contains("secret", StringComparison.Ordinal),
            "Key 对象输出必须脱敏");
        return Task.CompletedTask;
    }

    private static Task TestSettingsBounds()
    {
        var low = new AppSettings { RefreshSeconds = 1, Opacity = 0.1 };
        low.Normalize();
        Equal(AppSettings.MinRefreshSeconds, low.RefreshSeconds, "刷新间隔下限");
        Near(AppSettings.MinOpacity, low.Opacity, 0.0001, "不透明度下限");

        var high = new AppSettings { RefreshSeconds = 1000, Opacity = 2.0 };
        high.Normalize();
        Equal(AppSettings.MaxRefreshSeconds, high.RefreshSeconds, "刷新间隔上限");
        Near(AppSettings.MaxOpacity, high.Opacity, 0.0001, "不透明度上限");

        var defaults = new AppSettings();
        defaults.Normalize();
        Equal(AppSettings.DefaultRefreshSeconds, defaults.RefreshSeconds, "默认刷新间隔");
        Near(0.97, defaults.Opacity, 0.0001, "默认不透明度");
        return Task.CompletedTask;
    }

    private static Task TestExtremeFraction()
    {
        var window = new GoUsageWindow(null, null, 1m, decimal.MaxValue);
        True(double.IsFinite(window.UsedFraction), "极端比例必须是有限值");
        Equal(1d, window.UsedFraction, "极端比例封顶");
        Equal(100d, window.UsedPercent, "极端百分比封顶");
        Equal(0m, window.RemainingUsd, "极端剩余额度不为负");
        return Task.CompletedTask;
    }

    private static Task TestStoredKeyPreservation()
    {
        var directory = Path.Combine(Path.GetTempPath(), "OpenCodeGoMonitor.Tests", Guid.NewGuid().ToString("N"));
        try
        {
            var store = new SettingsStore(directory);
            var settings = new AppSettings { ProtectedApiKey = "ciphertext-placeholder" };

            store.SetStoredApiKey(settings, null);
            Equal("ciphertext-placeholder", settings.ProtectedApiKey, "null 不清空已保存 Key");

            store.SetStoredApiKey(settings, "   ");
            Equal("ciphertext-placeholder", settings.ProtectedApiKey, "空白不清空已保存 Key");

            store.ClearStoredApiKey(settings);
            Equal<string?>(null, settings.ProtectedApiKey, "显式清除 Key");
            True(store.TryGetStoredApiKey(settings) is null, "清除后解析为空");
        }
        finally
        {
            TryDeleteDirectory(directory);
        }

        return Task.CompletedTask;
    }

    private static Task TestCorruptSettingsBackup()
    {
        var directory = Path.Combine(Path.GetTempPath(), "OpenCodeGoMonitor.Tests", Guid.NewGuid().ToString("N"));
        try
        {
            var store = new SettingsStore(directory);
            Directory.CreateDirectory(directory);
            const string broken = "{ \"refreshSeconds\": 60, broken";
            File.WriteAllText(store.FilePath, broken, new UTF8Encoding(encoderShouldEmitUTF8Identifier: false));

            var loaded = store.Load();
            Equal(AppSettings.DefaultRefreshSeconds, loaded.RefreshSeconds, "损坏文件回退默认值");
            True(store.LastLoadError is not null, "记录读取错误");
            True(store.LastLoadBackupPath is { } backup && File.Exists(backup), "生成备份文件");
            Equal(broken, File.ReadAllText(store.LastLoadBackupPath!, Encoding.UTF8), "备份内容与原文件一致");
        }
        finally
        {
            TryDeleteDirectory(directory);
        }

        return Task.CompletedTask;
    }

    private static async Task TestHttpErrorMapping()
    {
        await ExpectStatus(HttpStatusCode.Unauthorized, GoUsageErrorKind.InvalidKey, "401");
        await ExpectStatus(HttpStatusCode.Forbidden, GoUsageErrorKind.Permission, "403");
        await ExpectStatus(HttpStatusCode.NotFound, GoUsageErrorKind.NotSubscribed, "404");
        await ExpectStatus(HttpStatusCode.TooManyRequests, GoUsageErrorKind.RateLimited, "429");
        await ExpectStatus(HttpStatusCode.InternalServerError, GoUsageErrorKind.Server, "500");

        var successHandler = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new StringContent(SampleJson, Encoding.UTF8, "application/json")
        });
        using (var httpClient = new HttpClient(successHandler))
        using (var client = new GoUsageClient(httpClient))
        {
            var snapshot = await client.GetStatusAsync("oc_sk_unit_test_1234567890");
            Equal(7, snapshot.FiveHour.DisplayPercent, "成功响应解析");
        }

        var invalidKeyHandler = new StubHandler(_ => new HttpResponseMessage(HttpStatusCode.OK));
        using (var httpClient = new HttpClient(invalidKeyHandler))
        using (var client = new GoUsageClient(httpClient))
        {
            await ExpectException(
                GoUsageErrorKind.Configuration,
                () => client.GetStatusAsync("oc_sk_invalid key with space"),
                "非法 Key 在发请求前被拒绝");
            Equal(0, invalidKeyHandler.Calls, "非法 Key 不发起请求");
        }

        var timeoutHandler = new StubHandler(_ => throw new TaskCanceledException("timeout"));
        using (var httpClient = new HttpClient(timeoutHandler))
        using (var client = new GoUsageClient(httpClient))
        {
            await ExpectException(
                GoUsageErrorKind.Network,
                () => client.GetStatusAsync("oc_sk_unit_test_1234567890"),
                "超时映射为网络错误");
        }

        var networkHandler = new StubHandler(_ => throw new HttpRequestException("offline"));
        using (var httpClient = new HttpClient(networkHandler))
        using (var client = new GoUsageClient(httpClient))
        {
            await ExpectException(
                GoUsageErrorKind.Network,
                () => client.GetStatusAsync("oc_sk_unit_test_1234567890"),
                "连接失败映射为网络错误");
        }
    }

    private static async Task ExpectStatus(HttpStatusCode status, GoUsageErrorKind expected, string name)
    {
        var handler = new StubHandler(_ => new HttpResponseMessage(status));
        using var httpClient = new HttpClient(handler);
        using var client = new GoUsageClient(httpClient);
        await ExpectException(
            expected,
            () => client.GetStatusAsync("oc_sk_unit_test_1234567890"),
            name);
        True(handler.Calls == 1, $"{name} 只发起一次请求");
    }

    private static async Task ExpectException(
        GoUsageErrorKind expected,
        Func<Task<GoUsageSnapshot>> action,
        string name)
    {
        try
        {
            await action();
            throw new InvalidOperationException($"断言失败：{name}，预期抛出 GoUsageException");
        }
        catch (GoUsageException exception)
        {
            Equal(expected, exception.Kind, name);
        }
    }

    private static void TryDeleteDirectory(string directory)
    {
        try
        {
            if (Directory.Exists(directory))
            {
                Directory.Delete(directory, recursive: true);
            }
        }
        catch (Exception exception) when (exception is IOException or UnauthorizedAccessException)
        {
        }
    }

    private sealed class StubHandler : HttpMessageHandler
    {
        private readonly Func<HttpRequestMessage, HttpResponseMessage> _responder;

        public StubHandler(Func<HttpRequestMessage, HttpResponseMessage> responder)
        {
            _responder = responder;
        }

        public int Calls { get; private set; }

        protected override Task<HttpResponseMessage> SendAsync(
            HttpRequestMessage request,
            CancellationToken cancellationToken)
        {
            Calls++;
            try
            {
                return Task.FromResult(_responder(request));
            }
            catch (Exception exception)
            {
                return Task.FromException<HttpResponseMessage>(exception);
            }
        }
    }

    private sealed class SkipException : Exception
    {
        public SkipException(string message)
            : base(message)
        {
        }
    }

    private static void True(bool condition, string name)
    {
        if (!condition)
        {
            throw new InvalidOperationException($"断言失败：{name}");
        }
    }

    private static void AssertWindowInvariants(GoUsageWindow window, string name)
    {
        True(window.UsedFraction is >= 0d and <= 1d, $"{name}使用比例在 0~1");
        True(window.DisplayPercent is >= 0 and <= 100, $"{name}百分比在 0~100");
        True(window.RemainingUsd >= 0m, $"{name}剩余额度不为负");
    }

    private static void Equal<T>(T expected, T actual, string name)
    {
        if (!EqualityComparer<T>.Default.Equals(expected, actual))
        {
            throw new InvalidOperationException($"断言失败：{name}，期望 {expected}，实际 {actual}");
        }
    }

    private static void Near(decimal expected, decimal actual, decimal tolerance, string name)
    {
        if (Math.Abs(expected - actual) > tolerance)
        {
            throw new InvalidOperationException($"断言失败：{name}，期望 {expected}，实际 {actual}");
        }
    }

    private static void Near(double expected, double actual, double tolerance, string name)
    {
        if (Math.Abs(expected - actual) > tolerance)
        {
            throw new InvalidOperationException($"断言失败：{name}，期望 {expected}，实际 {actual}");
        }
    }
}

