use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{Manager, State, WebviewWindow};

use crate::apikey;
use crate::client::UsageClient;
use crate::error::{AppError, ErrorKind};
use crate::models::{StatusResult, UsageSnapshot};
use crate::secret::SecretStore;
use crate::settings::{AppSettings, SettingsStore};
use crate::window_state;

/// 应用全局状态。用 Arc 是为了让命令里的异步请求不持锁。
pub struct AppState {
    pub settings_store: SettingsStore,
    pub client: Arc<UsageClient>,
    pub settings: std::sync::Mutex<AppSettings>,
    /// 托盘是否创建成功。为 false 时窗口关闭必须真正退出，
    /// 否则进程会失去唯一入口（窗口隐藏 + 无托盘）。
    pub tray_ready: std::sync::Mutex<bool>,
    /// 最近一次成功的额度快照，供托盘菜单展示。
    pub latest_snapshot: std::sync::Mutex<Option<UsageSnapshot>>,
    /// 托盘菜单里三行用量文本的句柄。TrayIcon 不提供菜单 getter，
    /// 所以在建菜单时把句柄存下来，刷新时直接改文字。
    pub tray_summary_items:
        [std::sync::Mutex<Option<tauri::menu::MenuItem<tauri::Wry>>>; 3],
}

impl AppState {
    pub fn new(settings_store: SettingsStore, settings: AppSettings) -> Self {
        Self {
            settings_store,
            client: Arc::new(UsageClient::new()),
            settings: std::sync::Mutex::new(settings),
            tray_ready: std::sync::Mutex::new(false),
            latest_snapshot: std::sync::Mutex::new(None),
            tray_summary_items: [
                std::sync::Mutex::new(None),
                std::sync::Mutex::new(None),
                std::sync::Mutex::new(None),
            ],
        }
    }

    pub fn snapshot_settings(&self) -> AppSettings {
        self.settings
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn is_tray_ready(&self) -> bool {
        self.tray_ready.lock().map(|guard| *guard).unwrap_or(false)
    }

    /// 记录最新快照并刷新托盘菜单里的用量文本。
    pub fn record_snapshot(&self, snapshot: &UsageSnapshot) {
        if let Ok(mut guard) = self.latest_snapshot.lock() {
            *guard = Some(snapshot.clone());
        }
    }

    pub fn snapshot_of_latest(&self) -> Option<UsageSnapshot> {
        self.latest_snapshot.lock().ok().and_then(|guard| guard.clone())
    }
}

// ---------- 额度查询 ----------

/// 用自解析的 Key 查一次额度。
#[tauri::command]
pub async fn fetch_status(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<StatusResult, AppError> {
    let resolved = apikey::resolve(&state, false).ok_or_else(|| {
        AppError::configuration("未找到 API Key，点击右上角设置。")
    })?;

    let snapshot = state.client.get_status(&resolved.key).await?;

    // 记下这次结果，托盘菜单据此显示用量
    state.record_snapshot(&snapshot);
    crate::refresh_tray_summary(&app);

    Ok(StatusResult {
        snapshot,
        source: resolved.source,
    })
}

/// 校验一个待保存的 Key，并返回这次验证拿到的额度。
/// 前端据此确认 Key 有效后才真正写盘。
///
/// `ignore_stored = true` 用于「清除已保存的 Key」流程：此时要验证的是
/// 清除之后会用的 Key（环境变量 / CC Switch），而不是即将被删掉的那个。
#[tauri::command]
pub async fn verify_api_key(
    state: State<'_, AppState>,
    api_key: String,
    ignore_stored: Option<bool>,
) -> Result<StatusResult, AppError> {
    let ignore_stored = ignore_stored.unwrap_or(false);
    let trimmed = api_key.trim();
    let candidate = if trimmed.is_empty() {
        // 留空 = 沿用当前解析到的 Key
        apikey::resolve(&state, ignore_stored).ok_or_else(|| {
            AppError::configuration("未找到 API Key。请粘贴一个 OpenCode API Key 后再保存。")
        })?
    } else {
        apikey::ResolvedApiKey {
            key: trimmed.to_string(),
            source: "手动输入".to_string(),
        }
    };

    let snapshot = state.client.get_status(&candidate.key).await?;
    Ok(StatusResult {
        snapshot,
        source: candidate.source,
    })
}

// ---------- Key 管理 ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyInfo {
    pub has_stored_key: bool,
    pub source: Option<String>,
}

/// 只返回来源标签，永远不回传明文。
#[tauri::command]
pub fn detect_key(state: State<'_, AppState>, ignore_stored: bool) -> KeyInfo {
    let directory = state.settings_store.directory();
    KeyInfo {
        has_stored_key: SecretStore::new(directory).get().is_some(),
        source: apikey::detect_source(&state, ignore_stored),
    }
}

#[tauri::command]
pub fn save_api_key(state: State<'_, AppState>, api_key: String) -> Result<bool, AppError> {
    let trimmed = api_key.trim();
    if trimmed.is_empty() {
        // 与原实现一致：空白输入是 no-op，绝不能顺手清掉已保存的 Key
        return Ok(false);
    }

    let directory = state.settings_store.directory();
    Ok(SecretStore::new(directory).set(trimmed))
}

#[tauri::command]
pub fn clear_api_key(state: State<'_, AppState>) -> bool {
    let directory = state.settings_store.directory();
    SecretStore::new(directory).clear()
}

// ---------- 设置 ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPayload {
    pub settings: AppSettings,
    pub has_stored_key: bool,
    pub startup_enabled: bool,
}

#[tauri::command]
pub fn load_settings(state: State<'_, AppState>) -> SettingsPayload {
    SettingsPayload {
        settings: state.snapshot_settings(),
        has_stored_key: SecretStore::new(state.settings_store.directory())
            .get()
            .is_some(),
        startup_enabled: false,
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsUpdate {
    pub refresh_seconds: i64,
    pub opacity: f64,
    pub topmost: bool,
    pub launch_at_startup: bool,
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, AppState>,
    update: SettingsUpdate,
) -> Result<AppSettings, AppError> {
    let mut settings = state.snapshot_settings();
    settings.refresh_seconds = update.refresh_seconds;
    settings.opacity = update.opacity;
    settings.topmost = update.topmost;
    settings.launch_at_startup = update.launch_at_startup;
    settings.normalize();

    state
        .settings_store
        .save(&settings)
        .map_err(|error| AppError::configuration(format!("保存设置失败：{error}")))?;

    if let Ok(mut guard) = state.settings.lock() {
        *guard = settings.clone();
    }

    Ok(settings)
}

// ---------- 窗口几何 ----------

#[tauri::command]
pub fn persist_window_geometry(window: WebviewWindow, state: State<'_, AppState>) {
    let Some((left, top, width, height)) = window_state::current_geometry(&window) else {
        return;
    };

    let mut settings = state.snapshot_settings();
    settings.window_left = Some(left);
    settings.window_top = Some(top);
    settings.window_width = Some(width);
    settings.window_height = Some(height);

    let _ = state.settings_store.save(&settings);
    if let Ok(mut guard) = state.settings.lock() {
        *guard = settings;
    }
}

// ---------- 窗口外观 ----------

/// 设置主窗口置顶。设置窗跟随同一状态，避免它单独压在其他应用之上。
#[tauri::command]
pub fn apply_always_on_top(window: WebviewWindow, enabled: bool) -> Result<(), AppError> {
    window
        .set_always_on_top(enabled)
        .map_err(|error| AppError::new(ErrorKind::Configuration, error.to_string()))?;

    // 设置窗跟随主窗口的置顶状态；失败不影响主窗口已生效的结果
    if let Some(settings_window) = window.app_handle().get_webview_window(crate::SETTINGS_LABEL) {
        if let Err(error) = settings_window.set_always_on_top(enabled) {
            eprintln!("同步设置窗置顶失败：{error}");
        }
    }

    Ok(())
}

#[tauri::command]
pub fn open_settings_window(app: tauri::AppHandle) -> Result<(), AppError> {
    crate::open_settings(&app)
}

/// 隐藏主窗口。托盘不可用时不能隐藏——那会让应用失去所有入口。
#[tauri::command]
pub fn hide_main_window(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    if !state.is_tray_ready() {
        return Err(AppError::new(
            ErrorKind::Configuration,
            "系统托盘不可用，窗口保持显示。",
        ));
    }

    window
        .hide()
        .map_err(|error| AppError::new(ErrorKind::Configuration, error.to_string()))
}

#[tauri::command]
pub fn show_main_window(app: tauri::AppHandle) -> Result<(), AppError> {
    let Some(window) = app.get_webview_window("main") else {
        return Err(AppError::new(ErrorKind::Configuration, "主窗口不存在。"));
    };

    window
        .show()
        .map_err(|error| AppError::new(ErrorKind::Configuration, error.to_string()))?;
    let _ = window.set_focus();
    Ok(())
}

#[tauri::command]
pub fn exit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// 仅开发期使用：把主窗口调整到指定逻辑尺寸，便于验证 330×226 / 640×360 两个极限。
#[cfg(debug_assertions)]
#[tauri::command]
pub fn debug_set_window_size(app: tauri::AppHandle, width: f64, height: f64) -> Result<(), AppError> {
    let Some(window) = app.get_webview_window("main") else {
        return Err(AppError::new(ErrorKind::Configuration, "主窗口不存在。"));
    };

    window
        .set_size(tauri::LogicalSize::new(width, height))
        .map_err(|error| AppError::new(ErrorKind::Configuration, error.to_string()))
}
