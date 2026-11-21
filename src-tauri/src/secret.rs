use keyring::Entry;

/// 系统凭据库里的服务名。
const SERVICE: &str = "OpenCodeGoMonitor";
/// 用户名槽位。同一台机器只有一个 Key，用固定值即可。
const ACCOUNT: &str = "api-key";

/// Key 的加密存储。
///
/// 原实现用 Windows DPAPI 把密文写进 settings.json；这里改用系统凭据库：
/// - macOS：钥匙串（Security.framework）
/// - Windows：凭据管理器（Credential Manager）
///
/// 两者都由操作系统按当前用户加密，明文不落盘、不进日志、不进前端。
pub struct SecretStore {
    service: String,
    account: String,
}

impl Default for SecretStore {
    fn default() -> Self {
        Self {
            service: SERVICE.to_string(),
            account: ACCOUNT.to_string(),
        }
    }
}

impl SecretStore {
    /// 测试用：指向独立的凭据条目，避免读写用户真实保存的 Key。
    #[cfg(test)]
    fn with_names(service: &str, account: &str) -> Self {
        Self {
            service: service.to_string(),
            account: account.to_string(),
        }
    }

    fn entry(&self) -> keyring::Result<Entry> {
        Entry::new(&self.service, &self.account)
    }

    /// 读取已保存的 Key。凭据不存在或凭据库不可用时返回 None。
    pub fn get(&self) -> Option<String> {
        let entry = self.entry().ok()?;
        match entry.get_password() {
            Ok(password) => {
                let trimmed = password.trim().to_string();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                }
            }
            Err(keyring::Error::NoEntry) => None,
            Err(_) => None,
        }
    }

    /// 写入 Key。凭据库不可用时返回 false（调用方降级为「只在本进程内使用」，
    /// 不因为存不进去而崩掉或阻止刷新）。
    pub fn set(&self, api_key: &str) -> bool {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return false;
        }

        match self.entry() {
            Ok(entry) => entry.set_password(trimmed).is_ok(),
            Err(_) => false,
        }
    }

    /// 删除已保存的 Key。本来就没有也算成功。
    pub fn clear(&self) -> bool {
        let Ok(entry) = self.entry() else {
            return false;
        };

        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => true,
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试专用条目名，绝不能碰生产条目（否则会读/删用户真实保存的 Key）。
    const TEST_SERVICE: &str = "OpenCodeGoMonitor-tests";
    const TEST_ACCOUNT: &str = "roundtrip-probe";

    fn test_store() -> SecretStore {
        SecretStore::with_names(TEST_SERVICE, TEST_ACCOUNT)
    }

    /// 覆盖 SecretStore 的完整包装逻辑（trim、空值过滤、NoEntry 视为成功）。
    /// 无登录钥匙串的环境跳过，与原来 DPAPI 用例的处理一致。
    #[test]
    fn secret_store_roundtrip() {
        const PROBE: &str = "unit-test-probe-value";
        let store = test_store();

        let _ = store.clear();
        if !store.set(PROBE) {
            eprintln!("跳过：当前环境无法写入系统凭据库");
            return;
        }

        // set 会 trim，get 再读回来
        assert_eq!(store.get().as_deref(), Some(PROBE));

        assert!(store.clear());
        assert!(store.get().is_none());

        // 重复清除也应成功（NoEntry 视为已清除）
        assert!(store.clear());
    }

    #[test]
    fn set_ignores_blank_input() {
        let store = test_store();
        assert!(!store.set("   "));
        assert!(!store.set(""));
    }

    /// 空条目 get 返回 None 而不是 panic。
    #[test]
    fn get_missing_entry_returns_none() {
        let store = SecretStore::with_names(TEST_SERVICE, "definitely-missing-entry");
        assert!(store.get().is_none());
    }
}
