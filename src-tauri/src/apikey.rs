use crate::ccswitch;
use crate::client::looks_like_api_key;
use crate::secret::SecretStore;

/// 一条解析出来的 Key 与它的来源标签。
///
/// 来源标签直接展示给用户（"已保存的设置" / "环境变量" / "CC Switch"），
/// 与 ApiKeyResolver 的中文标签保持一致。
pub struct ResolvedApiKey {
    pub key: String,
    pub source: String,
}

impl std::fmt::Debug for ResolvedApiKey {
    /// 永远不打印明文 Key。
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResolvedApiKey")
            .field("source", &self.source)
            .field("key", &"***")
            .finish()
    }
}

/// Key 解析顺序，与 ApiKeyResolver.Resolve 完全一致：
/// 1. 本机保存的 Key（`api-key.txt`）
/// 2. 环境变量 `OPENCODE_GO_API_KEY`
/// 3. CC Switch 数据库
///
/// `ignore_stored` 用于设置窗口的「清除已保存的 Key」流程。
pub fn resolve(state: &crate::commands::AppState, ignore_stored: bool) -> Option<ResolvedApiKey> {
    if !ignore_stored {
        let directory = state.settings_store.directory();
        if let Some(stored) = SecretStore::new(directory).get() {
            if looks_like_api_key(&stored) {
                return Some(ResolvedApiKey {
                    key: stored,
                    source: "已保存的设置".to_string(),
                });
            }
        }
    }

    let environment_key = std::env::var("OPENCODE_GO_API_KEY")
        .ok()
        .map(|value| value.trim().to_string());
    if let Some(key) = environment_key {
        if looks_like_api_key(&key) {
            return Some(ResolvedApiKey {
                key,
                source: "环境变量".to_string(),
            });
        }
    }

    if let Some(found) = ccswitch::try_read_api_key(None) {
        if looks_like_api_key(&found.key) {
            return Some(ResolvedApiKey {
                key: found.key,
                source: found.source,
            });
        }
    }

    None
}

/// 只返回来源标签，不返回明文 —— 供设置窗展示「自动读取：…」。
pub fn detect_source(
    state: &crate::commands::AppState,
    ignore_stored: bool,
) -> Option<String> {
    resolve(state, ignore_stored).map(|resolved| resolved.source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_never_contains_key() {
        let resolved = ResolvedApiKey {
            key: "oc_sk_secret_value_1234567890".to_string(),
            source: "测试".to_string(),
        };
        let text = format!("{resolved:?}");
        assert!(!text.contains("secret"));
        assert!(text.contains("***"));
    }
}
