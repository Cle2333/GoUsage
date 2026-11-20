use std::time::Duration;

use crate::error::{AppError, ErrorKind};
use crate::models::UsageSnapshot;
use crate::parser::parse_status;

/// 与 GoUsageClient.StatusEndpoint 一致。
pub const STATUS_ENDPOINT: &str = "https://opencode.ai/console/api/go/status";

/// API Key 格式校验，逐条对齐 ApiKeyResolver.LooksLikeApiKey：
/// 去空白后长度 16~512，且不含空白与控制字符。
pub fn looks_like_api_key(key: &str) -> bool {
    if key.trim().is_empty() {
        return false;
    }

    let trimmed = key.trim();
    let length_ok = (16..=512).contains(&trimmed.chars().count());
    length_ok
        && trimmed
            .chars()
            .all(|character| !character.is_whitespace() && !character.is_control())
}

/// 额度查询客户端。
///
/// 与原实现一致：连接超时 10 秒，整体超时 20 秒。
/// HTTP 状态码到错误类型的映射和中文文案逐条对齐 GoUsageClient.CreateStatusException。
pub struct UsageClient {
    http: reqwest::Client,
    endpoint: String,
    fetched_at: fn() -> String,
}

impl Default for UsageClient {
    fn default() -> Self {
        Self::new()
    }
}

impl UsageClient {
    pub fn new() -> Self {
        Self::with_endpoint(STATUS_ENDPOINT)
    }

    /// 测试用：允许把 endpoint 指向本地假服务器。
    pub fn with_endpoint(endpoint: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .user_agent("OpenCodeGoMonitor/1.0")
            .build()
            .expect("构建 HTTP 客户端失败");

        Self {
            http,
            endpoint: endpoint.into(),
            fetched_at: default_timestamp,
        }
    }

    pub async fn get_status(&self, api_key: &str) -> Result<UsageSnapshot, AppError> {
        self.fetch(api_key).await
    }

    async fn fetch(&self, api_key: &str) -> Result<UsageSnapshot, AppError> {
        if api_key.trim().is_empty() {
            return Err(AppError::configuration("尚未配置 OpenCode API Key。"));
        }

        let trimmed_key = api_key.trim();
        if !looks_like_api_key(trimmed_key) {
            return Err(AppError::configuration(
                "API Key 格式无效，请检查是否包含空格或控制字符。",
            ));
        }

        let response = self
            .http
            .get(&self.endpoint)
            .header(reqwest::header::ACCEPT, "application/json")
            .bearer_auth(trimmed_key)
            .send()
            .await
            .map_err(map_transport_error)?;

        let status = response.status();
        if !status.is_success() {
            return Err(status_error(status.as_u16()));
        }

        let body = response
            .text()
            .await
            .map_err(|_| AppError::network("无法读取 OpenCode 的响应内容，请检查网络或代理。"))?;

        parse_status(&body, (self.fetched_at)())
    }
}

fn default_timestamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn map_transport_error(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::network("连接 OpenCode 超时，请检查网络或代理。")
    } else {
        AppError::network("无法连接 OpenCode，请检查网络或代理。")
    }
}

/// 状态码 → 错误类型与文案，原样对应 CreateStatusException 的 switch。
fn status_error(code: u16) -> AppError {
    match code {
        401 => AppError::new(
            ErrorKind::InvalidKey,
            "API Key 无效或已过期，请在设置中更新。",
        ),
        403 => AppError::new(
            ErrorKind::Permission,
            "这个 API Key 没有读取 Go 额度的权限。",
        ),
        404 => AppError::new(
            ErrorKind::NotSubscribed,
            "当前账号未开通 OpenCode Go，或接口地址已变更。",
        ),
        429 => AppError::new(ErrorKind::RateLimited, "请求过于频繁，请稍后再刷新。"),
        _ => AppError::new(
            ErrorKind::Server,
            format!("OpenCode 返回 HTTP {code}，请稍后重试。"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const VALID_KEY: &str = "oc_sk_unit_test_1234567890";

    fn sample_json() -> &'static str {
        crate::parser::SAMPLE_JSON
    }

    async fn client_for(server: &MockServer) -> UsageClient {
        UsageClient::with_endpoint(format!("{}/console/api/go/status", server.uri()))
    }

    #[tokio::test]
    async fn unauthorized_maps_to_invalid_key() {
        assert_eq!(status_error(401).kind, ErrorKind::InvalidKey);
    }

    #[tokio::test]
    async fn forbidden_maps_to_permission() {
        assert_eq!(status_error(403).kind, ErrorKind::Permission);
    }

    #[tokio::test]
    async fn not_found_maps_to_not_subscribed() {
        assert_eq!(status_error(404).kind, ErrorKind::NotSubscribed);
    }

    #[tokio::test]
    async fn too_many_requests_maps_to_rate_limited() {
        assert_eq!(status_error(429).kind, ErrorKind::RateLimited);
    }

    #[tokio::test]
    async fn server_error_maps_to_server() {
        assert_eq!(status_error(500).kind, ErrorKind::Server);
        assert_eq!(status_error(500).message, "OpenCode 返回 HTTP 500，请稍后重试。");
    }

    #[tokio::test]
    async fn parses_successful_response() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/console/api/go/status"))
            .and(header("authorization", format!("Bearer {VALID_KEY}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "application/json")
                    .set_body_string(sample_json()),
            )
            .mount(&server)
            .await;

        let client = client_for(&server).await;
        let snapshot = client.get_status(VALID_KEY).await.unwrap();
        assert_eq!(snapshot.five_hour.display_percent, 7);
    }

    #[tokio::test]
    async fn maps_http_status_from_live_server() {
        for (status, expected) in [
            (401u16, ErrorKind::InvalidKey),
            (403, ErrorKind::Permission),
            (404, ErrorKind::NotSubscribed),
            (429, ErrorKind::RateLimited),
            (500, ErrorKind::Server),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(status))
                .expect(1)
                .mount(&server)
                .await;

            let client = client_for(&server).await;
            let error = client.get_status(VALID_KEY).await.unwrap_err();
            assert_eq!(error.kind, expected, "HTTP {status}");
        }
    }

    #[tokio::test]
    async fn invalid_key_is_rejected_before_request() {
        let server = MockServer::start().await;
        // 不挂任何 mock：只要真发出请求就会 404 而不是 Configuration
        let client = client_for(&server).await;
        let error = client
            .get_status("oc_sk_invalid key with space")
            .await
            .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Configuration);
        // 断言零请求
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn empty_key_is_rejected() {
        let client = UsageClient::new();
        let error = client.get_status("   ").await.unwrap_err();
        assert_eq!(error.kind, ErrorKind::Configuration);
    }

    #[test]
    fn key_validation_boundaries() {
        assert!(!looks_like_api_key(""));
        assert!(!looks_like_api_key("                "));
        assert!(!looks_like_api_key(&"a".repeat(15)));
        assert!(looks_like_api_key(&"a".repeat(16)));
        assert!(looks_like_api_key(&"a".repeat(512)));
        assert!(!looks_like_api_key(&"a".repeat(513)));
        assert!(!looks_like_api_key("oc_sk_valid_key_with space"));
        assert!(!looks_like_api_key("oc_sk_valid_key_with\ttab"));
        assert!(!looks_like_api_key("oc_sk_valid_key_with\nnewline"));
    }
}
