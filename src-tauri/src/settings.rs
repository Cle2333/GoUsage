use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const DEFAULT_REFRESH_SECONDS: i64 = 60;
pub const MIN_REFRESH_SECONDS: i64 = 15;
pub const MAX_REFRESH_SECONDS: i64 = 300;
pub const MIN_OPACITY: f64 = 0.60;
pub const MAX_OPACITY: f64 = 1.0;

/// 与 legacy/.../Settings/AppSettings.cs 字段一一对应。
///
/// Key 不存在这里：它单独存同目录下的 `api-key.txt`（权限 0600），
/// 这样设置文件损坏重建时也不会把 Key 一起丢掉。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub window_left: Option<f64>,
    #[serde(default)]
    pub window_top: Option<f64>,
    #[serde(default)]
    pub window_width: Option<f64>,
    #[serde(default)]
    pub window_height: Option<f64>,
    #[serde(default = "default_refresh_seconds")]
    pub refresh_seconds: i64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default)]
    pub topmost: bool,
    #[serde(default)]
    pub launch_at_startup: bool,
}

fn default_refresh_seconds() -> i64 {
    DEFAULT_REFRESH_SECONDS
}

fn default_opacity() -> f64 {
    0.97
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            window_left: None,
            window_top: None,
            window_width: None,
            window_height: None,
            refresh_seconds: DEFAULT_REFRESH_SECONDS,
            opacity: 0.97,
            topmost: false,
            launch_at_startup: false,
        }
    }
}

impl AppSettings {
    /// 与原 AppSettings.Normalize 一致：数值越界时夹到区间内。
    pub fn normalize(&mut self) {
        self.refresh_seconds = self
            .refresh_seconds
            .clamp(MIN_REFRESH_SECONDS, MAX_REFRESH_SECONDS);
        self.opacity = self.opacity.clamp(MIN_OPACITY, MAX_OPACITY);
    }
}

/// 设置读写。
///
/// 与原 SettingsStore 行为一致的关键点：**读取失败必须先备份原文件再回退默认值**，
/// 否则窗口位置自动保存会覆盖掉原文件（以及里面可能还有用的内容）。
pub struct SettingsStore {
    directory: PathBuf,
}

impl SettingsStore {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    pub fn file_path(&self) -> PathBuf {
        self.directory.join("settings.json")
    }

    /// 设置目录。API Key 文件也放在这里。
    pub fn directory(&self) -> &std::path::Path {
        &self.directory
    }

    /// 返回设置与读取错误（若有）。错误只用于提示，不影响启动。
    pub fn load(&self) -> (AppSettings, Option<LoadFailure>) {
        let path = self.file_path();
        if !path.is_file() {
            return (AppSettings::default(), None);
        }

        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                let backup = self.backup_unreadable_file();
                return (
                    AppSettings::default(),
                    Some(LoadFailure {
                        message: error.to_string(),
                        backup_path: backup,
                    }),
                );
            }
        };

        match serde_json::from_str::<AppSettings>(&text) {
            Ok(mut settings) => {
                settings.normalize();
                (settings, None)
            }
            Err(error) => {
                let backup = self.backup_unreadable_file();
                (
                    AppSettings::default(),
                    Some(LoadFailure {
                        message: error.to_string(),
                        backup_path: backup,
                    }),
                )
            }
        }
    }

    /// 先写临时文件再改名，避免写一半崩掉留下损坏的设定文件。
    pub fn save(&self, settings: &AppSettings) -> std::io::Result<()> {
        let mut normalized = settings.clone();
        normalized.normalize();

        std::fs::create_dir_all(&self.directory)?;
        let path = self.file_path();
        let temp_path = path.with_extension("json.tmp");
        let json = serde_json::to_string_pretty(&normalized)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        std::fs::write(&temp_path, json)?;
        std::fs::rename(&temp_path, &path)
    }

    fn backup_unreadable_file(&self) -> Option<PathBuf> {
        let path = self.file_path();
        if !path.is_file() {
            return None;
        }

        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let backup = self.directory.join(format!("settings.json.corrupt-{stamp}"));
        std::fs::copy(&path, &backup).ok().map(|_| backup)
    }
}

pub struct LoadFailure {
    pub message: String,
    pub backup_path: Option<PathBuf>,
}

/// 默认设置目录：macOS `~/Library/Application Support/ai.opencode.gomonitor`，
/// Windows `%LOCALAPPDATA%\ai.opencode.gomonitor`（与原 %LOCALAPPDATA%\OpenCodeGoMonitor 同层）。
pub fn default_settings_directory() -> PathBuf {
    directories::ProjectDirs::from("ai", "OpenCode", "OpenCodeGoMonitor")
        .map(|dirs| dirs.config_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn settings_bounds_are_clamped() {
        // 原 TestSettingsBounds
        let mut low = AppSettings {
            refresh_seconds: 1,
            opacity: 0.1,
            ..AppSettings::default()
        };
        low.normalize();
        assert_eq!(low.refresh_seconds, MIN_REFRESH_SECONDS);
        assert!((low.opacity - MIN_OPACITY).abs() < 1e-9);

        let mut high = AppSettings {
            refresh_seconds: 1000,
            opacity: 2.0,
            ..AppSettings::default()
        };
        high.normalize();
        assert_eq!(high.refresh_seconds, MAX_REFRESH_SECONDS);
        assert!((high.opacity - MAX_OPACITY).abs() < 1e-9);

        let mut defaults = AppSettings::default();
        defaults.normalize();
        assert_eq!(defaults.refresh_seconds, DEFAULT_REFRESH_SECONDS);
        assert!((defaults.opacity - 0.97).abs() < 1e-9);
    }

    #[test]
    fn settings_roundtrip_preserves_values() {
        let dir = TempDir::new().unwrap();
        let store = SettingsStore::new(dir.path());
        let settings = AppSettings {
            refresh_seconds: 60,
            opacity: 0.88,
            topmost: false,
            window_width: Some(428.0),
            window_height: Some(312.0),
            window_left: Some(100.0),
            window_top: Some(200.0),
            launch_at_startup: true,
        };

        store.save(&settings).unwrap();
        let (loaded, failure) = store.load();
        assert!(failure.is_none());
        assert_eq!(loaded.refresh_seconds, 60);
        assert!((loaded.opacity - 0.88).abs() < 1e-9);
        assert!(!loaded.topmost);
        assert_eq!(loaded.window_width, Some(428.0));
        assert_eq!(loaded.window_height, Some(312.0));
        assert!(loaded.launch_at_startup);
    }

    #[test]
    fn corrupt_settings_are_backed_up_before_fallback() {
        // 原 TestCorruptSettingsBackup
        let dir = TempDir::new().unwrap();
        let store = SettingsStore::new(dir.path());
        std::fs::create_dir_all(dir.path()).unwrap();
        let broken = "{ \"refreshSeconds\": 60, broken";
        std::fs::write(store.file_path(), broken).unwrap();

        let (loaded, failure) = store.load();
        assert_eq!(loaded.refresh_seconds, DEFAULT_REFRESH_SECONDS);

        let failure = failure.expect("必须报告读取错误");
        assert!(!failure.message.is_empty());
        let backup = failure.backup_path.expect("必须生成备份文件");
        assert!(backup.is_file());
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), broken);
    }

    #[test]
    fn missing_settings_file_uses_defaults_without_error() {
        let dir = TempDir::new().unwrap();
        let store = SettingsStore::new(dir.path());
        let (loaded, failure) = store.load();
        assert!(failure.is_none());
        assert_eq!(loaded.refresh_seconds, DEFAULT_REFRESH_SECONDS);
    }

    #[test]
    fn partial_settings_file_fills_defaults() {
        let dir = TempDir::new().unwrap();
        let store = SettingsStore::new(dir.path());
        std::fs::create_dir_all(dir.path()).unwrap();
        std::fs::write(store.file_path(), r#"{"opacity": 0.9}"#).unwrap();

        let (loaded, failure) = store.load();
        assert!(failure.is_none());
        assert!((loaded.opacity - 0.9).abs() < 1e-9);
        assert_eq!(loaded.refresh_seconds, DEFAULT_REFRESH_SECONDS);
        // 字段缺失时默认不置顶
        assert!(!loaded.topmost);
    }

    /// 隐私要求：设置文件里不能出现任何 Key 相关明文。
    #[test]
    fn settings_file_never_contains_api_key_fields() {
        let dir = TempDir::new().unwrap();
        let store = SettingsStore::new(dir.path());
        store.save(&AppSettings::default()).unwrap();
        let text = std::fs::read_to_string(store.file_path()).unwrap();
        assert!(!text.contains("apiKey"));
        assert!(!text.contains("protectedApiKey"));
    }
}
