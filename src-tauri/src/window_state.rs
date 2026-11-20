use tauri::{LogicalPosition, LogicalSize, Monitor, WebviewWindow};

use crate::settings::AppSettings;

/// 屏幕边缘留白，与原 MainWindow.ScreenMargin 一致。
pub const SCREEN_MARGIN: f64 = 22.0;

/// 窗口尺寸限制，必须与 legacy MainWindow 的四个常量
/// 和 tauri.conf.json 的 min/max 同时保持一致。
pub const MIN_WINDOW_WIDTH: f64 = 330.0;
pub const MAX_WINDOW_WIDTH: f64 = 640.0;
pub const MIN_WINDOW_HEIGHT: f64 = 226.0;
pub const MAX_WINDOW_HEIGHT: f64 = 360.0;

/// 把一个尺寸夹到允许范围内。非有限值回退到默认值，
/// 对应原 ClampWindowDimension 的 double.IsFinite 检查。
pub fn clamp_dimension(value: Option<f64>, fallback: f64, minimum: f64, maximum: f64) -> f64 {
    match value {
        Some(dimension) if dimension.is_finite() => dimension.clamp(minimum, maximum),
        _ => fallback,
    }
}

/// 保存下来的矩形是否与任一显示器有交集。
///
/// 原实现只判断虚拟屏幕整体，这里逐个显示器判断：拔掉副屏后，
/// 落在已消失屏幕上的坐标会被判定为不可见，从而回到主屏右下角。
pub fn intersects_any_monitor(
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    monitors: &[Monitor],
) -> bool {
    let right = left + width;
    let bottom = top + height;

    monitors.iter().any(|monitor| {
        let scale = monitor.scale_factor();
        let position = monitor.position();
        let size = monitor.size();
        let monitor_left = position.x as f64 / scale;
        let monitor_top = position.y as f64 / scale;
        let monitor_right = monitor_left + size.width as f64 / scale;
        let monitor_bottom = monitor_top + size.height as f64 / scale;

        left < monitor_right && right > monitor_left && top < monitor_bottom && bottom > monitor_top
    })
}

/// 主显示器工作区右下角的位置（逻辑坐标）。
pub fn bottom_right_position(
    work_area: (f64, f64, f64, f64),
    width: f64,
    height: f64,
) -> (f64, f64) {
    let (left, top, area_width, area_height) = work_area;
    (
        left + area_width - width - SCREEN_MARGIN,
        top + area_height - height - SCREEN_MARGIN,
    )
}

/// 按设置恢复窗口位置与尺寸。设置里没有可用坐标时落到右下角。
pub fn restore_position(window: &WebviewWindow, settings: &AppSettings, default_width: f64, default_height: f64) {
    let width = clamp_dimension(
        settings.window_width,
        default_width,
        MIN_WINDOW_WIDTH,
        MAX_WINDOW_WIDTH,
    );
    let height = clamp_dimension(
        settings.window_height,
        default_height,
        MIN_WINDOW_HEIGHT,
        MAX_WINDOW_HEIGHT,
    );

    let _ = window.set_size(LogicalSize::new(width, height));

    if let (Some(left), Some(top)) = (settings.window_left, settings.window_top) {
        if left.is_finite() && top.is_finite() {
            let monitors = window.available_monitors().unwrap_or_default();
            if intersects_any_monitor(left, top, width, height, &monitors) {
                let _ = window.set_position(LogicalPosition::new(left, top));
                return;
            }
        }
    }

    move_to_bottom_right(window, width, height);
}

fn move_to_bottom_right(window: &WebviewWindow, width: f64, height: f64) {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };

    let scale = monitor.scale_factor();
    let position = monitor.position();
    let work_area = monitor.work_area();

    let left = position.x as f64 / scale + work_area.position.x as f64 / scale;
    let top = position.y as f64 / scale + work_area.position.y as f64 / scale;
    let area_width = work_area.size.width as f64 / scale;
    let area_height = work_area.size.height as f64 / scale;

    let (x, y) = bottom_right_position((left, top, area_width, area_height), width, height);
    let _ = window.set_position(LogicalPosition::new(x, y));
}

/// 当前窗口的几何信息，用于写回设置。
pub fn current_geometry(window: &WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;

    let left = position.x as f64 / scale;
    let top = position.y as f64 / scale;
    let width = size.width as f64 / scale;
    let height = size.height as f64 / scale;

    if !left.is_finite() || !top.is_finite() || !width.is_finite() || !height.is_finite() {
        return None;
    }

    Some((left, top, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_out_of_range_dimensions() {
        assert_eq!(clamp_dimension(Some(200.0), 372.0, 330.0, 640.0), 330.0);
        assert_eq!(clamp_dimension(Some(900.0), 372.0, 330.0, 640.0), 640.0);
        assert_eq!(clamp_dimension(Some(400.0), 372.0, 330.0, 640.0), 400.0);
    }

    #[test]
    fn falls_back_on_invalid_dimensions() {
        assert_eq!(clamp_dimension(None, 372.0, 330.0, 640.0), 372.0);
        assert_eq!(clamp_dimension(Some(f64::NAN), 372.0, 330.0, 640.0), 372.0);
        assert_eq!(
            clamp_dimension(Some(f64::INFINITY), 372.0, 330.0, 640.0),
            372.0
        );
    }

    #[test]
    fn bottom_right_accounts_for_margin() {
        // 1440x900 工作区，窗口 372x236
        let (x, y) = bottom_right_position((0.0, 0.0, 1440.0, 900.0), 372.0, 236.0);
        assert_eq!(x, 1440.0 - 372.0 - 22.0);
        assert_eq!(y, 900.0 - 236.0 - 22.0);
    }
}
