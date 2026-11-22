mod apikey;
mod ccswitch;
mod client;
mod commands;
mod error;
mod models;
mod parser;
mod secret;
mod settings;
mod tray_summary;
mod window_state;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

use commands::AppState;
use settings::{default_settings_directory, SettingsStore};

/// 设置窗口的标签。主窗口固定叫 "main"（tauri.conf.json 里定义）。
const SETTINGS_LABEL: &str = "settings";

/// 托盘菜单里三行用量信息的 id，用于刷新文字。
const TRAY_SUMMARY_IDS: [&str; 3] = ["summary-5h", "summary-week", "summary-month"];

/// 刷新托盘菜单的用量行。
///
/// TrayIcon 没有菜单 getter，所以菜单项的句柄在建好菜单后存进 AppState，
/// 这里直接拿句柄改文字。这些项只做展示，`enabled=false` 不可点击。
pub fn refresh_tray_summary(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let snapshot = state.snapshot_of_latest();
    let now = chrono::Local::now();
    let lines = tray_summary::summarize_snapshot(snapshot.as_ref(), now);

    for (slot, text) in state.tray_summary_items.iter().zip(lines.iter()) {
        let Ok(guard) = slot.lock() else {
            continue;
        };
        let Some(item) = guard.as_ref() else {
            continue;
        };
        if let Err(error) = item.set_text(text) {
            eprintln!("更新托盘用量文字失败：{error}");
        }
    }
}

/// 打开（或聚焦）设置窗口。
///
/// 设置窗口用独立 webview 承载 settings.html，对应原 SettingsWindow。
/// 设置窗口跟随主窗口的置顶状态：主窗口置顶时设置窗也置顶，
/// 否则设置窗只是普通窗口（不长期压在其他应用之上）。
pub fn open_settings(app: &tauri::AppHandle) -> Result<(), error::AppError> {
    let main_topmost = app
        .get_webview_window("main")
        .and_then(|window| window.is_always_on_top().ok())
        .unwrap_or(false);

    if let Some(existing) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = existing.set_always_on_top(main_topmost);
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let builder = tauri::WebviewWindowBuilder::new(
        app,
        SETTINGS_LABEL,
        tauri::WebviewUrl::App("settings.html".into()),
    )
    .title("OpenCode Go 设置")
    .inner_size(424.0, 620.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(main_topmost)
    .skip_taskbar(true)
    .visible(false)
    .center();

    builder
        .build()
        .map_err(|error| {
            error::AppError::new(error::ErrorKind::Configuration, format!("无法打开设置窗口：{error}"))
        })?
        .show()
        .map_err(|error| {
            error::AppError::new(error::ErrorKind::Configuration, format!("无法显示设置窗口：{error}"))
        })?;

    Ok(())
}

/// 切换主窗口显示状态（托盘菜单与双击图标）。
fn toggle_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };

    match window.is_visible() {
        Ok(true) => {
            let _ = window.hide();
        }
        _ => {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }
}

fn build_tray(app: &tauri::AppHandle) -> Result<(), String> {
    let menu_error = |error: tauri::Error| error.to_string();

    // 顶部三行用量摘要：只读展示，因此 enabled=false
    let now = chrono::Local::now();
    let lines = tray_summary::summarize_snapshot(None, now);
    let summary_5h = MenuItem::with_id(app, TRAY_SUMMARY_IDS[0], &lines[0], false, None::<&str>)
        .map_err(menu_error)?;
    let summary_week = MenuItem::with_id(app, TRAY_SUMMARY_IDS[1], &lines[1], false, None::<&str>)
        .map_err(menu_error)?;
    let summary_month = MenuItem::with_id(app, TRAY_SUMMARY_IDS[2], &lines[2], false, None::<&str>)
        .map_err(menu_error)?;
    let summary_separator = PredefinedMenuItem::separator(app).map_err(menu_error)?;

    let toggle_item = MenuItem::with_id(app, "toggle", "显示 / 隐藏", true, None::<&str>)
        .map_err(menu_error)?;
    let refresh_item = MenuItem::with_id(app, "refresh", "立即刷新", true, None::<&str>)
        .map_err(menu_error)?;
    let settings_item = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)
        .map_err(menu_error)?;
    let separator = PredefinedMenuItem::separator(app).map_err(menu_error)?;
    let exit_item = MenuItem::with_id(app, "exit", "退出", true, None::<&str>).map_err(menu_error)?;

    let menu = Menu::with_items(
        app,
        &[
            &summary_5h,
            &summary_week,
            &summary_month,
            &summary_separator,
            &toggle_item,
            &refresh_item,
            &settings_item,
            &separator,
            &exit_item,
        ],
    )
    .map_err(menu_error)?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .tooltip("OpenCode Go 额度监视器")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle_main_window(app),
            "refresh" => {
                // 让前端自己触发刷新，保证 UI 忙碌态与请求同步
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.emit("tray-refresh", ());
                }
            }
            "settings" => {
                let _ = open_settings(app);
            }
            "exit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray.app_handle());
            }
        });

    // macOS 菜单栏图标用 template 模式，自动适配浅色/深色菜单栏
    #[cfg(target_os = "macos")]
    {
        // 不用 expect：图标损坏时应该退化为失败返回，而不是在 setup 里 panic
        match tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png")) {
            Ok(tray_icon) => {
                builder = builder.icon(tray_icon).icon_as_template(true);
            }
            Err(error) => {
                return Err(format!("内置托盘图标无法解码：{error}"));
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        // Windows/Linux 用彩色应用图标
        if let Some(icon) = app.default_window_icon().cloned() {
            builder = builder.icon(icon);
        }
    }

    builder.build(app).map_err(|error| error.to_string())?;

    // 存下句柄，供 refresh_tray_summary 改文字
    let state = app.state::<AppState>();
    for (slot, item) in state
        .tray_summary_items
        .iter()
        .zip([summary_5h.clone(), summary_week.clone(), summary_month.clone()])
    {
        if let Ok(mut guard) = slot.lock() {
            *guard = Some(item);
        }
    }

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let settings_store = SettingsStore::new(default_settings_directory());
    let (settings, load_failure) = settings_store.load();
    let state = AppState::new(settings_store, settings);

    let builder = tauri::Builder::default();

    // 单实例插件必须第一个注册：后一个实例会把事件转给已有实例然后退出。
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));

    let builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::fetch_status,
            commands::verify_api_key,
            commands::detect_key,
            commands::save_api_key,
            commands::clear_api_key,
            commands::load_settings,
            commands::save_settings,
            commands::persist_window_geometry,
            commands::apply_always_on_top,
            commands::open_settings_window,
            commands::hide_main_window,
            commands::show_main_window,
            commands::exit_app,
            #[cfg(debug_assertions)]
            commands::debug_set_window_size,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();

            // macOS：不显示 Dock 图标，等价于原 ShowInTaskbar=False
            #[cfg(target_os = "macos")]
            {
                let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }

            // 托盘失败不能只打日志：主窗口 skipTaskbar=true、关闭即隐藏，
            // 没有托盘时进程会彻底不可达（只能强杀）。这里记录状态，
            // 让关闭行为退化为「真正关闭」，并把窗口显示出来。
            let tray_ready = match build_tray(&handle) {
                Ok(()) => true,
                Err(error) => {
                    eprintln!("托盘创建失败，退化为窗口关闭即退出：{error}");
                    false
                }
            };
            *handle.state::<AppState>().tray_ready.lock().unwrap() = tray_ready;

            let window = app
                .get_webview_window("main")
                .expect("main 窗口必须由 tauri.conf.json 创建");

            // 恢复窗口位置与外观
            let state = app.state::<AppState>();
            let settings = state.snapshot_settings();
            window_state::restore_position(&window, &settings, 372.0, 236.0);
            let _ = window.set_always_on_top(settings.topmost);

            // --minimized：开机启动时静默进入托盘。
            // 托盘不可用时必须显示窗口，否则应用会以不可见状态启动。
            let start_minimized = std::env::args()
                .any(|argument| argument.eq_ignore_ascii_case("--minimized"));
            if !start_minimized || !state.is_tray_ready() {
                let _ = window.show();
            }

            // 设置文件损坏时的提示
            if let Some(failure) = load_failure {
                let detail = match failure.backup_path {
                    Some(path) => {
                        format!(
                            "设置文件读取失败，已使用默认设置。\n原设置文件已备份到：\n{}",
                            path.display()
                        )
                    }
                    None => "设置文件读取失败，已使用默认设置。原设置文件未能备份。".to_string(),
                };
                eprintln!("{detail}（原因：{}）", failure.message);
                let _ = window.emit("settings-load-failure", detail);
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }

            if let WindowEvent::CloseRequested { api, .. } = event {
                // 托盘可用时：关闭 = 隐藏到托盘。
                // 托盘不可用时：真的关闭，否则窗口藏起来就再也叫不出来了。
                let tray_ready = window
                    .app_handle()
                    .state::<AppState>()
                    .is_tray_ready();
                if tray_ready {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Tauri 应用启动失败");

    builder.run(|_app, event| {
        if let RunEvent::ExitRequested { code, api, .. } = event {
            if should_stay_resident(code) {
                api.prevent_exit();
            }
        }
    });
}

/// 是否应该拦下这次退出请求（让进程继续常驻托盘）。
///
/// Tauri 的 `ExitRequested` 有两条来源：
/// - 所有窗口被销毁：`code` 为 `None` → 拦住，托盘常驻。
/// - 显式 `app.exit(code)`（托盘「退出」菜单）：`code` 为 `Some` → 放行。
///
/// 早期实现无条件 `prevent_exit()`，把 `app.exit(0)` 自己也拦掉了，
/// 表现为托盘「退出」点了没反应、进程杀不掉。这个函数把规则固化下来。
fn should_stay_resident(code: Option<i32>) -> bool {
    code.is_none()
}

#[cfg(test)]
mod tests {
    use super::should_stay_resident;

    #[test]
    fn window_close_keeps_process_resident() {
        // 所有窗口关闭时 code 为 None，必须拦住以保持托盘常驻
        assert!(should_stay_resident(None));
    }

    #[test]
    fn explicit_exit_is_not_blocked() {
        // 托盘「退出」走 app.exit(0)，必须放行
        assert!(!should_stay_resident(Some(0)));
        assert!(!should_stay_resident(Some(1)));
    }
}
