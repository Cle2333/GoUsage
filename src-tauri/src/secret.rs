//! API Key 的本地存储。
//!
//! 直接以明文写进设置目录下的 `api-key.txt`，文件权限设为 0600（仅当前用户可读）。
//!
//! 为什么不用系统凭据库：macOS 钥匙串会在每次访问时弹授权框，无人应答就永久阻塞，
//! 把整个 UI 一起冻死（实测锁屏状态下必现）。这个工具的 Key 只是一个额度查询凭证，
//! 明文 + 0600 权限的取舍更符合实际使用场景。

use std::path::{Path, PathBuf};

/// Key 文件名，与 `settings.json` 放在同一目录。
const API_KEY_FILE: &str = "api-key.txt";

/// Key 存储。目录由调用方指定（通常是设置目录）。
pub struct SecretStore {
    directory: PathBuf,
}

impl SecretStore {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    fn file_path(&self) -> PathBuf {
        self.directory.join(API_KEY_FILE)
    }

    /// 读取 Key。文件不存在或内容为空时返回 None。
    pub fn get(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.file_path()).ok()?;
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }

    /// 写入 Key。返回是否成功。
    pub fn set(&self, api_key: &str) -> bool {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            return false;
        }

        if std::fs::create_dir_all(&self.directory).is_err() {
            return false;
        }

        let path = self.file_path();
        if std::fs::write(&path, trimmed).is_err() {
            return false;
        }

        restrict_permissions(&path)
    }

    /// 删除已保存的 Key。本来就没有也算成功。
    pub fn clear(&self) -> bool {
        match std::fs::remove_file(self.file_path()) {
            Ok(()) => true,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
            Err(_) => false,
        }
    }
}

/// 把文件权限收紧到 0600（仅所有者可读写）。
///
/// 非 Unix 平台（Windows）跳过：那边没有 POSIX 权限位，
/// 文件默认放在用户自己的 AppData 目录下，已受用户账户隔离。
#[cfg(unix)]
fn restrict_permissions(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).is_ok()
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn roundtrip() {
        let dir = TempDir::new().unwrap();
        let store = SecretStore::new(dir.path());

        assert!(store.get().is_none(), "初始状态应为空");
        assert!(store.set("test-key-value-123456"));
        assert_eq!(store.get().as_deref(), Some("test-key-value-123456"));

        assert!(store.clear());
        assert!(store.get().is_none());
        // 重复清除也应成功
        assert!(store.clear());
    }

    #[test]
    fn set_ignores_blank_input() {
        let dir = TempDir::new().unwrap();
        let store = SecretStore::new(dir.path());
        assert!(!store.set("   "));
        assert!(!store.set(""));
        assert!(store.get().is_none());
    }

    #[test]
    fn get_trims_whitespace() {
        let dir = TempDir::new().unwrap();
        let store = SecretStore::new(dir.path());
        std::fs::write(dir.path().join(API_KEY_FILE), "  key-with-spaces  \n").unwrap();
        assert_eq!(store.get().as_deref(), Some("key-with-spaces"));
    }

    #[test]
    fn blank_file_reads_as_none() {
        let dir = TempDir::new().unwrap();
        let store = SecretStore::new(dir.path());
        std::fs::write(dir.path().join(API_KEY_FILE), "   \n\n").unwrap();
        assert!(store.get().is_none());
    }

    /// 文件必须只有当前用户可读写，否则同机其他账户能看到 Key。
    #[cfg(unix)]
    #[test]
    fn file_permissions_are_0600() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new().unwrap();
        let store = SecretStore::new(dir.path());
        assert!(store.set("permission-probe-key"));

        let mode = std::fs::metadata(dir.path().join(API_KEY_FILE))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "Key 文件权限必须是 0600，实际 {mode:o}");
    }
}
