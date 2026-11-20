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
pub struct SecretStore;

impl SecretStore {
    fn entry() -> keyring::Result<Entry> {
        Entry::new(SERVICE, ACCOUNT)
    }

    /// 读取已保存的 Key。凭据不存在或凭据库不可用时返回 None。
    pub fn get() -> Option<String> {
        let entry = Self::entry().ok()?;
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
    pub fn set(api_key: &str) -> bool {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return false;
        }

        match Self::entry() {
            Ok(entry) => entry.set_password(trimmed).is_ok(),
            Err(_) => false,
        }
    }

    /// 删除已保存的 Key。本来就没有也算成功。
    pub fn clear() -> bool {
        let Ok(entry) = Self::entry() else {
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

    /// 钥匙串读写往返。CI 或没有登录钥匙串的环境会跳过，
    /// 与原来 DPAPI 用例在无 UserProfile 环境标记跳过的处理一致。
    #[test]
    fn keyring_roundtrip() {
        const PROBE: &str = "oc_sk_keyring_probe_1234567890";

        if !SecretStore::set(PROBE) {
            eprintln!("跳过：当前环境无法写入系统凭据库");
            return;
        }

        assert_eq!(SecretStore::get().as_deref(), Some(PROBE));
        assert!(SecretStore::clear());
        assert!(SecretStore::get().is_none());
    }

    #[test]
    fn set_ignores_blank_input() {
        assert!(!SecretStore::set("   "));
    }

    #[test]
    fn clear_is_idempotent() {
        // 连清两次都不能报错
        let _ = SecretStore::clear();
        let _ = SecretStore::clear();
    }
}
