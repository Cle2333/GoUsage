//! 托盘菜单里的用量摘要文案。
//!
//! 文案必须与 `src/lib/format.ts` 保持一致——同一份信息在卡片和托盘菜单
//! 两处展示，措辞不同会让用户以为是两个数。

use crate::models::{UsageSnapshot, UsageWindow};

/// 单个额度窗口的菜单项文字，例如 `5 小时：已用 7% · 4 小时后重置`。
pub fn summarize_window(label: &str, window: &UsageWindow, now: chrono::DateTime<chrono::Local>) -> String {
    let percent = percent_text(window);
    let reset = reset_text(window.resets_at.as_deref(), now);
    format!("{label}：{percent} · {reset}")
}

/// 三组额度的摘要（不含标题行）。用临时数据或未刷新时返回提示文案。
pub fn summarize_snapshot(
    snapshot: Option<&UsageSnapshot>,
    now: chrono::DateTime<chrono::Local>,
) -> [String; 3] {
    match snapshot {
        Some(snapshot) => [
            summarize_window("5 小时", &snapshot.five_hour, now),
            summarize_window("本周", &snapshot.week, now),
            summarize_window("本月", &snapshot.month, now),
        ],
        None => [
            "5 小时：正在读取…".to_string(),
            "本周：正在读取…".to_string(),
            "本月：正在读取…".to_string(),
        ],
    }
}

/// 与 `percentText` 一致：0 用量显示 0%，不足 1% 显示 <1%，其余向下取整封顶 100%。
fn percent_text(window: &UsageWindow) -> String {
    if window.used_micro_cents == 0 {
        return "已用 0%".to_string();
    }

    if window.used_percent < 1.0 {
        return "已用 <1%".to_string();
    }

    let value = window.used_percent.min(100.0).floor() as u32;
    format!("已用 {value}%")
}

/// 与 `resetText` 一致。
fn reset_text(resets_at: Option<&str>, now: chrono::DateTime<chrono::Local>) -> String {
    let Some(text) = resets_at else {
        return "重置时间未知".to_string();
    };

    let Ok(target) = chrono::DateTime::parse_from_rfc3339(text) else {
        return "重置时间未知".to_string();
    };

    let remaining = target.with_timezone(&chrono::Local) - now;
    if remaining <= chrono::Duration::zero() {
        return "即将重置".to_string();
    }

    let minutes = remaining.num_minutes();
    if minutes < 1 {
        return "不到 1 分钟后重置".to_string();
    }

    let days = minutes / (24 * 60);
    let hours = (minutes % (24 * 60)) / 60;
    let rest_minutes = minutes % 60;

    if days > 0 {
        return if hours > 0 {
            format!("{days} 天 {hours} 小时后重置")
        } else {
            format!("{days} 天后重置")
        };
    }

    if hours > 0 {
        return if rest_minutes > 0 {
            format!("{hours} 小时 {rest_minutes} 分钟后重置")
        } else {
            format!("{hours} 小时后重置")
        };
    }

    format!("{rest_minutes} 分钟后重置")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::UsageWindow;
    use chrono::TimeZone;

    fn window(used: u128, limit: u128, resets_at: Option<&str>) -> UsageWindow {
        UsageWindow::new(
            None,
            resets_at.map(str::to_string),
            limit,
            used,
        )
    }

    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> chrono::DateTime<chrono::Local> {
        chrono::Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .single()
            .expect("有效时间")
    }

    // 以下断言与 src/lib/format.test.ts 逐条对应
    #[test]
    fn percent_matches_frontend() {
        assert_eq!(percent_text(&window(0, 100, None)), "已用 0%");
        assert_eq!(percent_text(&window(1, 1000, None)), "已用 <1%");
        // 19.852% 向下取整
        assert_eq!(percent_text(&window(198_520, 1_000_000, None)), "已用 19%");
        // 超 100% 封顶
        assert_eq!(percent_text(&window(1_250_000, 1_000_000, None)), "已用 100%");
    }

    #[test]
    fn reset_text_matches_frontend() {
        let now = local(2026, 10, 23, 5, 30);
        let resets = |offset: chrono::Duration| {
            let target = now + offset;
            Some(target.to_rfc3339())
        };

        assert_eq!(
            reset_text(resets(chrono::Duration::minutes(4 * 60 + 1)).as_deref(), now),
            "4 小时 1 分钟后重置"
        );
        assert_eq!(
            reset_text(resets(chrono::Duration::minutes(42)).as_deref(), now),
            "42 分钟后重置"
        );
        assert_eq!(
            reset_text(resets(chrono::Duration::seconds(30)).as_deref(), now),
            "不到 1 分钟后重置"
        );
        assert_eq!(
            reset_text(resets(chrono::Duration::seconds(-1)).as_deref(), now),
            "即将重置"
        );
        assert_eq!(reset_text(None, now), "重置时间未知");
        assert_eq!(
            reset_text(resets(chrono::Duration::days(2)).as_deref(), now),
            "2 天后重置"
        );
        assert_eq!(
            reset_text(resets(chrono::Duration::hours(4)).as_deref(), now),
            "4 小时后重置"
        );
    }

    #[test]
    fn full_line_combines_percent_and_reset() {
        let now = local(2026, 10, 23, 5, 30);
        let target = (now + chrono::Duration::minutes(4 * 60 + 1)).to_rfc3339();
        let window = window(198_520, 1_000_000, Some(&target));
        assert_eq!(
            summarize_window("5 小时", &window, now),
            "5 小时：已用 19% · 4 小时 1 分钟后重置"
        );
    }

    #[test]
    fn missing_snapshot_shows_loading_hint() {
        let now = local(2026, 10, 23, 5, 30);
        let lines = summarize_snapshot(None, now);
        assert_eq!(lines[0], "5 小时：正在读取…");
        assert_eq!(lines[2], "本月：正在读取…");
    }
}
