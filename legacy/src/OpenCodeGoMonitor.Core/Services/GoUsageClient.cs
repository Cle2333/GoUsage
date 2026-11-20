using System.Net;
using System.Net.Http.Headers;
using OpenCodeGoMonitor.Core.Models;

namespace OpenCodeGoMonitor.Core.Services;

public sealed class GoUsageClient : IDisposable
{
    public const string StatusEndpoint = "https://opencode.ai/console/api/go/status";

    private readonly HttpClient _httpClient;
    private readonly bool _ownsClient;

    public GoUsageClient(HttpClient? httpClient = null)
    {
        if (httpClient is null)
        {
            var handler = new SocketsHttpHandler
            {
                AutomaticDecompression = DecompressionMethods.All,
                ConnectTimeout = TimeSpan.FromSeconds(10)
            };

            _httpClient = new HttpClient(handler)
            {
                Timeout = TimeSpan.FromSeconds(20)
            };
            _ownsClient = true;
        }
        else
        {
            _httpClient = httpClient;
        }
    }

    public async Task<GoUsageSnapshot> GetStatusAsync(string apiKey, CancellationToken cancellationToken = default)
    {
        if (string.IsNullOrWhiteSpace(apiKey))
        {
            throw new GoUsageException("尚未配置 OpenCode API Key。", GoUsageErrorKind.Configuration);
        }

        var trimmedKey = apiKey.Trim();
        if (!ApiKeyResolver.LooksLikeApiKey(trimmedKey))
        {
            throw new GoUsageException("API Key 格式无效，请检查是否包含空格或控制字符。", GoUsageErrorKind.Configuration);
        }

        using var request = new HttpRequestMessage(HttpMethod.Get, StatusEndpoint);
        try
        {
            request.Headers.Authorization = new AuthenticationHeaderValue("Bearer", trimmedKey);
        }
        catch (Exception exception) when (exception is FormatException or ArgumentException)
        {
            throw new GoUsageException("API Key 格式无效，无法放入请求头。", GoUsageErrorKind.Configuration, innerException: exception);
        }

        request.Headers.Accept.Add(new MediaTypeWithQualityHeaderValue("application/json"));
        request.Headers.UserAgent.ParseAdd("OpenCodeGoMonitor/1.0");

        try
        {
            using var response = await _httpClient.SendAsync(
                request,
                HttpCompletionOption.ResponseContentRead,
                cancellationToken).ConfigureAwait(false);

            if (!response.IsSuccessStatusCode)
            {
                throw CreateStatusException(response.StatusCode);
            }

            var body = await response.Content.ReadAsStringAsync(cancellationToken).ConfigureAwait(false);
            return GoStatusParser.Parse(body, DateTimeOffset.UtcNow);
        }
        catch (GoUsageException)
        {
            throw;
        }
        catch (TaskCanceledException exception) when (!cancellationToken.IsCancellationRequested)
        {
            throw new GoUsageException("连接 OpenCode 超时，请检查网络或代理。", GoUsageErrorKind.Network, innerException: exception);
        }
        catch (HttpRequestException exception)
        {
            throw new GoUsageException("无法连接 OpenCode，请检查网络或代理。", GoUsageErrorKind.Network, innerException: exception);
        }
        catch (ObjectDisposedException exception)
        {
            throw new GoUsageException("额度客户端已关闭，请重新打开程序。", GoUsageErrorKind.Network, innerException: exception);
        }
    }

    private static GoUsageException CreateStatusException(HttpStatusCode statusCode)
    {
        var code = (int)statusCode;
        return statusCode switch
        {
            HttpStatusCode.Unauthorized => new GoUsageException(
                "API Key 无效或已过期，请在设置中更新。",
                GoUsageErrorKind.InvalidKey,
                code),
            HttpStatusCode.Forbidden => new GoUsageException(
                "这个 API Key 没有读取 Go 额度的权限。",
                GoUsageErrorKind.Permission,
                code),
            HttpStatusCode.NotFound => new GoUsageException(
                "当前账号未开通 OpenCode Go，或接口地址已变更。",
                GoUsageErrorKind.NotSubscribed,
                code),
            HttpStatusCode.TooManyRequests => new GoUsageException(
                "请求过于频繁，请稍后再刷新。",
                GoUsageErrorKind.RateLimited,
                code),
            _ => new GoUsageException(
                $"OpenCode 返回 HTTP {code}，请稍后重试。",
                GoUsageErrorKind.Server,
                code)
        };
    }

    public void Dispose()
    {
        if (_ownsClient)
        {
            _httpClient.Dispose();
        }
    }
}

