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
    private static int _failed;

    private static async Task<int> Main()
    {
        Console.WriteLine(
            $"环境：用户={Environment.UserName}，UserProfile={Environment.GetFolderPath(Environment.SpecialFolder.UserProfile)}，"
            + $"USERPROFILE={Environment.GetEnvironmentVariable("USERPROFILE")}");

        await RunTest("解析真实结构的 Go 额度响应", TestParser);
        await RunTest("百分比向下取整", TestPercentFormatting);
        await RunTest("重置倒计时格式化", TestResetFormatting);
        await RunTest("设置文件与 Key 加密往返", TestSettingsRoundtrip);
        await RunTest("CC Switch Key 自动发现", TestCcSwitchDiscovery);

        if (string.Equals(Environment.GetEnvironmentVariable("OPENCODE_GO_LIVE_TEST"), "1", StringComparison.Ordinal))
        {
            await RunTest("真实接口联调", TestLiveApi);
        }

        Console.WriteLine();
        Console.WriteLine($"测试完成：{_passed} 通过，{_failed} 失败。");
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
        catch (Exception exception)
        {
            _failed++;
            Console.WriteLine($"失败  {name}");
            Console.WriteLine($"      {exception.Message}");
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
        Equal(DateTimeOffset.Parse("2026-10-23T09:31:28Z"), snapshot.FiveHour.ResetsAt, "重置时间");
        return Task.CompletedTask;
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
            store.SetStoredApiKey(settings, "oc_sk_unit_test_1234567890");
            store.Save(settings);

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
            try
            {
                if (Directory.Exists(directory))
                {
                    Directory.Delete(directory, recursive: true);
                }
            }
            catch (IOException)
            {
            }
        }

        return Task.CompletedTask;
    }

    private static Task TestCcSwitchDiscovery()
    {
        var key = CcSwitchCredentialReader.TryReadApiKey(out var source);
        if (key is null)
        {
            Console.WriteLine("      跳过：本机没有可读取的 CC Switch OpenCode Key");
            return Task.CompletedTask;
        }

        True(ApiKeyResolver.LooksLikeApiKey(key), "发现格式有效的 Key");
        True(!string.IsNullOrWhiteSpace(source), "发现来源");
        Console.WriteLine($"      来源：{source}，Key 长度：{key.Length}");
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
            True(snapshot.FiveHour.LimitMicroCents > 0, "5 小时额度大于 0");
            True(snapshot.Week.LimitMicroCents > 0, "周额度大于 0");
            True(snapshot.Month.LimitMicroCents > 0, "月额度大于 0");
        }
        finally
        {
            try
            {
                if (Directory.Exists(tempDirectory))
                {
                    Directory.Delete(tempDirectory, recursive: true);
                }
            }
            catch (IOException)
            {
            }
        }
    }

    private static void True(bool condition, string name)
    {
        if (!condition)
        {
            throw new InvalidOperationException($"断言失败：{name}");
        }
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

