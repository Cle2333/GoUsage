use serde::Serialize;

/// 1 USD = 100,000,000 microcents（与原实现的 MicroCentsPerDollar 一致）。
pub const MICRO_CENTS_PER_DOLLAR: u128 = 100_000_000;

/// 单个额度窗口。
///
/// 金额用 u128 存 microcents：原 C# 用 `decimal` 才能安全解析超大数值，
/// u128 提供等价的宽取值范围，且能精确比较。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindow {
    pub starts_at: Option<String>,
    pub resets_at: Option<String>,
    pub limit_micro_cents: u128,
    pub used_micro_cents: u128,
    /// 已用比例，0.0 ~ 1.0。
    pub used_fraction: f64,
    pub used_percent: f64,
    /// 向下取整，0 ~ 100。
    pub display_percent: u32,
    pub limit_usd: f64,
    pub used_usd: f64,
    pub remaining_usd: f64,
}

impl UsageWindow {
    pub fn new(
        starts_at: Option<String>,
        resets_at: Option<String>,
        limit_micro_cents: u128,
        used_micro_cents: u128,
    ) -> Self {
        let used_fraction = if limit_micro_cents == 0 || used_micro_cents == 0 {
            0.0
        } else {
            // 先转 f64 再相除；u128 -> f64 可能丢精度但对百分比展示无影响
            let fraction = used_micro_cents as f64 / limit_micro_cents as f64;
            if fraction.is_finite() {
                fraction.clamp(0.0, 1.0)
            } else {
                0.0
            }
        };

        let used_percent = used_fraction * 100.0;
        // 原实现：UsedMicroCents <= 0 时显示 0，否则 floor 后取非负
        let display_percent = if used_micro_cents == 0 {
            0
        } else {
            used_percent.floor().max(0.0) as u32
        };

        let limit_usd = limit_micro_cents as f64 / MICRO_CENTS_PER_DOLLAR as f64;
        let used_usd = used_micro_cents as f64 / MICRO_CENTS_PER_DOLLAR as f64;
        let remaining_usd = (limit_usd - used_usd).max(0.0);

        Self {
            starts_at,
            resets_at,
            limit_micro_cents,
            used_micro_cents,
            used_fraction,
            used_percent,
            display_percent,
            limit_usd,
            used_usd,
            remaining_usd,
        }
    }
}

/// 一次额度查询的完整结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSnapshot {
    pub product: String,
    pub plan_name: String,
    pub payment_method_kind: Option<String>,
    pub access_starts_at: Option<String>,
    pub access_ends_at: Option<String>,
    pub fetched_at: String,
    pub five_hour: UsageWindow,
    pub week: UsageWindow,
    pub month: UsageWindow,
}

impl UsageSnapshot {
    /// 与 GoUsageSnapshot.PlanName 的属性一致：
    /// "go" -> Go，"go-plus" -> Go Plus，其余非空原样返回，空则回退 "Go"。
    pub fn plan_name_for(product: &str) -> String {
        match product {
            "go" => "Go".to_string(),
            "go-plus" => "Go Plus".to_string(),
            _ if product.trim().is_empty() => "Go".to_string(),
            _ => product.to_string(),
        }
    }
}

/// 前端拿到的查询结果：额度快照 + Key 来源标签。
///
/// 注意 `source` 只是来源描述（"已保存的设置" / "环境变量" / "CC Switch"），
/// Key 明文永远不跨进程序列化。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusResult {
    #[serde(flatten)]
    pub snapshot: UsageSnapshot,
    pub source: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_name_matches_original_switch() {
        assert_eq!(UsageSnapshot::plan_name_for("go"), "Go");
        assert_eq!(UsageSnapshot::plan_name_for("go-plus"), "Go Plus");
        assert_eq!(UsageSnapshot::plan_name_for("go-pro"), "go-pro");
        assert_eq!(UsageSnapshot::plan_name_for(""), "Go");
        assert_eq!(UsageSnapshot::plan_name_for("   "), "Go");
    }

    #[test]
    fn extreme_fraction_is_finite_and_capped() {
        // 原 TestExtremeFraction：limit=1, used=decimal.MaxValue
        let window = UsageWindow::new(None, None, 1, u128::MAX);
        assert!(window.used_fraction.is_finite());
        assert_eq!(window.used_fraction, 1.0);
        assert_eq!(window.used_percent, 100.0);
        assert_eq!(window.remaining_usd, 0.0);
    }

    #[test]
    fn zero_used_reports_zero_percent() {
        let window = UsageWindow::new(None, None, 3_000_000_000, 0);
        assert_eq!(window.used_fraction, 0.0);
        assert_eq!(window.display_percent, 0);
    }

    #[test]
    fn micro_cents_to_usd_conversion() {
        let window = UsageWindow::new(None, None, 1_200_000_000, 88_874_915);
        assert_eq!(window.limit_usd, 12.0);
        assert!((window.used_usd - 0.88874915).abs() < 1e-9);
        // 向下取整
        assert_eq!(window.display_percent, 7);
    }
}
