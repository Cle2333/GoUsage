use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::client::looks_like_api_key;

/// CC Switch 数据库里的一条候选 Key 与来源标签。
pub struct CcSwitchKey {
    pub key: String,
    pub source: String,
}

/// 从 CC Switch 的 SQLite 库中查找 OpenCode 的 API Key。
///
/// 逐条对齐 legacy/.../Services/CcSwitchCredentialReader.cs：
/// SQL 与回退顺序保持一致，JSON 字段优先级为
/// `auth.OPENAI_API_KEY` → `options.apiKey` → 顶层 `apiKey`。
///
/// 任何失败（库不存在 / 表结构不同 / 无 sqlite 驱动）都返回 None，
/// 不向上抛错——它只是 Key 来源链的最后一环。
pub fn try_read_api_key(database_path: Option<&Path>) -> Option<CcSwitchKey> {
    let path = match database_path {
        Some(path) => path.to_path_buf(),
        None => default_database_path()?,
    };

    if !path.is_file() {
        return None;
    }

    let rows = query_first_column(&path).ok()?;
    for settings_config in rows.into_iter().flatten() {
        if !settings_config.to_lowercase().contains("opencode.ai") {
            continue;
        }

        let Ok(document) = serde_json::from_str::<Value>(&settings_config) else {
            continue;
        };

        if let Some(key) = read_key(&document) {
            if looks_like_api_key(&key) {
                return Some(CcSwitchKey {
                    key,
                    source: "CC Switch".to_string(),
                });
            }
        }
    }

    None
}

/// `~/.cc-switch/cc-switch.db`。原实现同样拼在用户主目录下。
fn default_database_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    Some(home.join(".cc-switch").join("cc-switch.db"))
}

/// 先按 is_current/sort_index/created_at 排序，失败再退回无序查询
/// （老版本 CC Switch 的库可能没有这些列）。
fn query_first_column(path: &Path) -> rusqlite::Result<Vec<Option<String>>> {
    use rusqlite::OpenFlags;

    let connection = rusqlite::Connection::open_with_flags(
        path,
        // 只读打开；以 URI 模式避免在 WAL 库上创建额外文件
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    connection.busy_timeout(std::time::Duration::from_millis(300))?;

    const FILTER: &str = "from providers
         where app_type in ('codex', 'opencode')
           and settings_config like '%opencode.ai%'";

    let ordered_sql = format!(
        "select settings_config {FILTER}
         order by is_current desc, sort_index asc, created_at desc
         limit 20"
    );
    let fallback_sql = format!("select settings_config {FILTER} limit 20");

    let collect = |sql: &str| -> rusqlite::Result<Vec<Option<String>>> {
        let mut statement = connection.prepare(sql)?;
        let rows = statement.query_map([], |row| row.get::<_, Option<String>>(0))?;
        rows.collect()
    };

    match collect(&ordered_sql) {
        Ok(rows) if !rows.is_empty() => Ok(rows),
        _ => collect(&fallback_sql),
    }
}

fn read_key(document: &Value) -> Option<String> {
    if let Some(auth) = document.get("auth") {
        if let Some(key) = auth.get("OPENAI_API_KEY").and_then(Value::as_str) {
            return Some(key.to_string());
        }
    }

    if let Some(options) = document.get("options") {
        if let Some(key) = options.get("apiKey").and_then(Value::as_str) {
            return Some(key.to_string());
        }
    }

    document.get("apiKey").and_then(Value::as_str).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use tempfile::TempDir;

    /// 建一个与 CC Switch 结构一致的库。
    fn create_database(dir: &TempDir) -> PathBuf {
        let path = dir.path().join("cc-switch.db");
        let connection = Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "create table providers (
                    id text primary key,
                    app_type text not null,
                    settings_config text not null,
                    is_current integer not null default 0,
                    sort_index integer not null default 0,
                    created_at text not null default ''
                );",
            )
            .unwrap();
        path
    }

    #[test]
    fn reads_auth_openai_api_key() {
        let dir = TempDir::new().unwrap();
        let path = create_database(&dir);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute(
                    "insert into providers (id, app_type, settings_config, is_current)
                     values ('1', 'opencode', ?1, 1)",
                    [r#"{"auth":{"OPENAI_API_KEY":"oc_sk_ccswitch_test_key_123"},"env":{"OPENAI_BASE_URL":"https://opencode.ai/zen/v1"}}"#],
                )
                .unwrap();
        }

        let found = try_read_api_key(Some(&path)).expect("应能读到 Key");
        assert_eq!(found.key, "oc_sk_ccswitch_test_key_123");
        assert_eq!(found.source, "CC Switch");
    }

    #[test]
    fn reads_options_api_key() {
        let dir = TempDir::new().unwrap();
        let path = create_database(&dir);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute(
                    "insert into providers (id, app_type, settings_config)
                     values ('1', 'opencode', ?1)",
                    [r#"{"options":{"baseURL":"https://opencode.ai/zen/v1","apiKey":"oc_sk_from_options_123456"}}"#],
                )
                .unwrap();
        }

        let found = try_read_api_key(Some(&path)).expect("应能读到 options.apiKey");
        assert_eq!(found.key, "oc_sk_from_options_123456");
    }

    #[test]
    fn reads_top_level_api_key() {
        let dir = TempDir::new().unwrap();
        let path = create_database(&dir);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute(
                    "insert into providers (id, app_type, settings_config)
                     values ('1', 'codex', ?1)",
                    [r#"{"apiKey":"oc_sk_top_level_12345678","base":"https://opencode.ai"}"#],
                )
                .unwrap();
        }

        let found = try_read_api_key(Some(&path)).unwrap();
        assert_eq!(found.key, "oc_sk_top_level_12345678");
    }

    #[test]
    fn prefers_current_provider() {
        let dir = TempDir::new().unwrap();
        let path = create_database(&dir);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute_batch(
                    r#"insert into providers (id, app_type, settings_config, is_current, sort_index)
                       values ('old', 'opencode', '{"apiKey":"oc_sk_old_provider_key_1111","base":"https://opencode.ai"}', 0, 0);
                       insert into providers (id, app_type, settings_config, is_current, sort_index)
                       values ('new', 'opencode', '{"apiKey":"oc_sk_new_provider_key_2222","base":"https://opencode.ai"}', 1, 0);"#,
                )
                .unwrap();
        }

        let found = try_read_api_key(Some(&path)).unwrap();
        assert_eq!(found.key, "oc_sk_new_provider_key_2222");
    }

    #[test]
    fn ignores_non_opencode_providers() {
        let dir = TempDir::new().unwrap();
        let path = create_database(&dir);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute(
                    "insert into providers (id, app_type, settings_config)
                     values ('1', 'claude', ?1)",
                    [r#"{"apiKey":"oc_sk_unrelated_1234567890"}"#],
                )
                .unwrap();
        }

        assert!(try_read_api_key(Some(&path)).is_none());
    }

    #[test]
    fn ignores_invalid_key_shape() {
        let dir = TempDir::new().unwrap();
        let path = create_database(&dir);
        {
            let connection = Connection::open(&path).unwrap();
            connection
                .execute(
                    "insert into providers (id, app_type, settings_config)
                     values ('1', 'opencode', ?1)",
                    [r#"{"apiKey":"short","base":"https://opencode.ai"}"#],
                )
                .unwrap();
        }

        assert!(try_read_api_key(Some(&path)).is_none());
    }

    #[test]
    fn missing_database_returns_none() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("nope.db");
        assert!(try_read_api_key(Some(&missing)).is_none());
    }

    #[test]
    fn malformed_database_returns_none() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("broken.db");
        std::fs::write(&path, b"this is not a sqlite database").unwrap();
        assert!(try_read_api_key(Some(&path)).is_none());
    }
}
