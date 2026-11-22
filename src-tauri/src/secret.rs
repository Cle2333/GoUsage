use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use keyring::Entry;

/// 系统凭据库里的服务名。
const SERVICE: &str = "OpenCodeGoMonitor";
/// 用户名槽位。同一台机器只有一个 Key，用固定值即可。
const ACCOUNT: &str = "api-key";

/// 连续失败多少次后停止访问凭据库。
///
/// macOS 上访问钥匙串可能弹出授权框；无人应答时调用会一直卡住（连带
/// UI 一起冻住）。达到阈值后直接跳过，让应用退化为「从环境变量 / CC Switch 找 Key」。
const MAX_CONSECUTIVE_FAILURES: u32 = 3;

/// 单次凭据库读取的超时。超时视为一次失败。
const KEYCHAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// 连续失败计数。成功一次就清零。
static CONSECUTIVE_FAILURES: AtomicU32 = AtomicU32::new(0);

/// 凭据库是否已被熔断（连续失败达阈值）。
pub fn is_circuit_open() -> bool {
    CONSECUTIVE_FAILURES.load(Ordering::Relaxed) >= MAX_CONSECUTIVE_FAILURES
}

fn record_failure() {
    let previous = CONSECUTIVE_FAILURES.fetch_add(1, Ordering::Relaxed);
    if previous + 1 == MAX_CONSECUTIVE_FAILURES {
        eprintln!(
            "系统凭据库连续 {MAX_CONSECUTIVE_FAILURES} 次不可用，本次运行内跳过，改用其它 Key 来源"
        );
    }
}

fn record_success() {
    CONSECUTIVE_FAILURES.store(0, Ordering::Relaxed);
}

/// 测试用：重置熔断状态（全局静态变量会在用例间互相影响）。
#[cfg(test)]
fn reset_circuit() {
    CONSECUTIVE_FAILURES.store(0, Ordering::Relaxed);
}

/// 在独立线程里跑一次凭据库操作，主线程最多等 [`KEYCHAIN_TIMEOUT`]。
///
/// 钥匙串 API 本身不可中断，所以只能靠线程 + 超时来避免 UI 被永久卡住。
fn run_with_timeout<T, F>(operation: F) -> Option<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(operation());
    });
    receiver.recv_timeout(KEYCHAIN_TIMEOUT).ok()
}

/// 一次读取的结果。
enum ReadOutcome {
    /// 读到了 Key。
    Key(String),
    /// 条目不存在或内容为空——凭据库本身是好的。
    Absent,
    /// 读取失败或超时。
    Failed,
}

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

    /// 读取已保存的 Key。
    ///
    /// 熔断：连续 [`MAX_CONSECUTIVE_FAILURES`] 次失败后本次运行内直接返回 None，
    /// 不再访问凭据库。每次访问都带 [`KEYCHAIN_TIMEOUT`] 超时——macOS 的授权框
    /// 无人应答时调用会永久阻塞，超时能把它变成一次「失败」而不是卡死 UI。
    pub fn get(&self) -> Option<String> {
        if is_circuit_open() {
            return None;
        }

        match self.read_with_timeout() {
            ReadOutcome::Key(key) => {
                record_success();
                Some(key)
            }
            // 条目不存在是正常状态，说明凭据库可用
            ReadOutcome::Absent => {
                record_success();
                None
            }
            ReadOutcome::Failed => {
                record_failure();
                None
            }
        }
    }

    /// 在独立线程里读，主线程最多等 [`KEYCHAIN_TIMEOUT`]。
    ///
    /// 用线程而不是给 `get_password()` 加超时参数，是因为钥匙串调用本身不可中断；
    /// 超时后让那个线程自行结束即可，不影响后续流程。
    fn read_with_timeout(&self) -> ReadOutcome {
        let Ok(entry) = self.entry() else {
            return ReadOutcome::Failed;
        };

        run_with_timeout(move || match entry.get_password() {
            Ok(password) => {
                let trimmed = password.trim().to_string();
                if trimmed.is_empty() {
                    ReadOutcome::Absent
                } else {
                    ReadOutcome::Key(trimmed)
                }
            }
            Err(keyring::Error::NoEntry) => ReadOutcome::Absent,
            Err(_) => ReadOutcome::Failed,
        })
        .unwrap_or(ReadOutcome::Failed)
    }

    /// 写入 Key。凭据库不可用时返回 false（调用方降级为「只在本进程内使用」，
    /// 不因为存不进去而崩掉或阻止刷新）。熔断期间直接失败。
    pub fn set(&self, api_key: &str) -> bool {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return false;
        }
        if is_circuit_open() {
            return false;
        }

        let Ok(entry) = self.entry() else {
            record_failure();
            return false;
        };

        let key = trimmed.to_string();
        let succeeded =
            run_with_timeout(move || entry.set_password(&key).is_ok()).unwrap_or(false);
        if succeeded {
            record_success();
        } else {
            record_failure();
        }
        succeeded
    }

    /// 删除已保存的 Key。本来就没有也算成功。
    pub fn clear(&self) -> bool {
        if is_circuit_open() {
            return false;
        }
        let Ok(entry) = self.entry() else {
            record_failure();
            return false;
        };

        let cleared = run_with_timeout(move || {
            matches!(
                entry.delete_credential(),
                Ok(()) | Err(keyring::Error::NoEntry)
            )
        })
        .unwrap_or(false);

        if cleared {
            record_success();
        } else {
            record_failure();
        }
        cleared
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

    // 熔断相关的用例会改全局状态，用互斥串行化避免互相干扰
    static CIRCUIT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// 连续 3 次失败后熔断，之后即使凭据库恢复也不再访问。
    #[test]
    fn circuit_opens_after_three_failures() {
        let _guard = CIRCUIT_LOCK.lock().unwrap();
        reset_circuit();

        assert!(!is_circuit_open());
        record_failure();
        record_failure();
        assert!(!is_circuit_open(), "两次失败还不该熔断");
        record_failure();
        assert!(is_circuit_open(), "第三次失败后必须熔断");

        reset_circuit();
        assert!(!is_circuit_open());
    }

    /// 熔断后 get 直接返回 None，不再触碰凭据库。
    #[test]
    fn circuit_open_skips_keychain_read() {
        let _guard = CIRCUIT_LOCK.lock().unwrap();
        reset_circuit();
        for _ in 0..MAX_CONSECUTIVE_FAILURES {
            record_failure();
        }
        assert!(is_circuit_open());

        // 即便条目存在也读不到——因为根本没去访问
        let store = test_store();
        assert!(store.get().is_none(), "熔断期间必须直接返回 None");

        reset_circuit();
    }

    /// 一次成功要把连续失败计数清零。
    #[test]
    fn success_resets_failure_count() {
        let _guard = CIRCUIT_LOCK.lock().unwrap();
        reset_circuit();
        record_failure();
        record_failure();
        record_success();
        assert!(!is_circuit_open());
        record_failure();
        record_failure();
        assert!(!is_circuit_open(), "成功后应重新计数");
        reset_circuit();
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
