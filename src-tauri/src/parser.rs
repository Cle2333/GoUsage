use serde_json::Value;

use crate::error::{AppError, ErrorKind};
use crate::models::{UsageSnapshot, UsageWindow};

/// 真实接口响应结构的样本，测试共用（也用于 client 的 wiremock 假响应）。
#[cfg(test)]
pub(crate) const SAMPLE_JSON: &str = r#"{
  "subscriberUserId": "user_test",
  "product": "go",
  "renewalProduct": "go",
  "paymentMethodKind": "alipay",
  "access": {
    "startsAt": "2026-09-29T14:16:33.000Z",
    "endsAt": "2026-10-29T14:16:33.000Z",
    "cancelAtPeriodEnd": false,
    "meters": {
      "fiveHour": {
        "startsAt": "2026-10-23T04:31:28.000Z",
        "resetsAt": "2026-10-23T09:31:28.000Z",
        "limitMicroCents": "1200000000",
        "usedMicroCents": "88874915"
      },
      "week": {
        "startsAt": "2026-10-19T00:00:00.000Z",
        "resetsAt": "2026-10-26T00:00:00.000Z",
        "limitMicroCents": "3000000000",
        "usedMicroCents": "595571264"
      },
      "month": {
        "resetsAt": "2026-10-29T14:16:33.000Z",
        "limitMicroCents": "6000000000",
        "usedMicroCents": "2138147456"
      }
    }
  }
}"#;

/// 解析 OpenCode 的 `/console/api/go/status` 响应。
///
/// 逐条对齐 legacy/src/OpenCodeGoMonitor.Core/Services/GoStatusParser.cs：
/// - 空响应 / 非法 JSON / 字段缺失 / 金额非法 → Protocol
/// - 缺少 `access` → NotSubscribed
/// - 金额支持字符串与数字两种写法，字符串走十进制解析
pub fn parse_status(json: &str, fetched_at: impl Into<String>) -> Result<UsageSnapshot, AppError> {
    if json.trim().is_empty() {
        return Err(AppError::protocol("OpenCode 返回了空响应。"));
    }

    let root: Value = serde_json::from_str(json)
        .map_err(|_| AppError::protocol("OpenCode 返回了无法识别的数据格式。"))?;

    let root = root
        .as_object()
        .ok_or_else(|| AppError::protocol("OpenCode 返回了无法识别的数据格式。"))?;

    // access 缺失或类型不对 → 未订阅
    let access = match root.get("access") {
        Some(Value::Object(access)) => access,
        _ => {
            return Err(AppError::new(
                ErrorKind::NotSubscribed,
                "当前账号没有可用的 OpenCode Go 订阅。",
            ))
        }
    };

    let meters = match access.get("meters") {
        Some(Value::Object(meters)) => meters,
        _ => return Err(AppError::protocol("OpenCode 返回的额度数据缺少 meters。")),
    };

    let (Some(five_hour), Some(week), Some(month)) = (
        meters.get("fiveHour"),
        meters.get("week"),
        meters.get("month"),
    ) else {
        return Err(AppError::protocol("OpenCode 返回的额度窗口不完整。"));
    };

    let product = get_string(root, "product").unwrap_or_else(|| "go".to_string());
    let plan_name = UsageSnapshot::plan_name_for(&product);

    Ok(UsageSnapshot {
        payment_method_kind: get_string(root, "paymentMethodKind"),
        access_starts_at: get_string(access, "startsAt"),
        access_ends_at: get_string(access, "endsAt"),
        plan_name,
        product,
        fetched_at: fetched_at.into(),
        five_hour: parse_window(five_hour)?,
        week: parse_window(week)?,
        month: parse_window(month)?,
    })
}

fn parse_window(element: &Value) -> Result<UsageWindow, AppError> {
    let Some(object) = element.as_object() else {
        return Err(AppError::protocol("OpenCode 返回了无效的额度窗口。"));
    };

    let limit = read_amount(object.get("limitMicroCents"), "limitMicroCents")?;
    let used = read_amount(object.get("usedMicroCents"), "usedMicroCents")?;

    if limit == 0 {
        return Err(AppError::protocol("OpenCode 返回的额度数值无效。"));
    }
    // used 是 u128，负数在解析阶段就会失败

    Ok(UsageWindow::new(
        get_string(object, "startsAt"),
        get_string(object, "resetsAt"),
        limit,
        used,
    ))
}

/// 金额字段既可能是 JSON 数字，也可能是数字字符串。
/// 原 C# 用 `decimal.TryParse(NumberStyles.Number)`，这里只接受十进制整数部分
/// （microcents 语义上就是整数）。
fn read_amount(value: Option<&Value>, name: &str) -> Result<u128, AppError> {
    let Some(value) = value else {
        return Err(AppError::protocol(format!(
            "OpenCode 返回的额度数据缺少 {name}。"
        )));
    };

    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            // 负号单独拦掉，给出与 C# 一致的「数值无效」而不是「类型无效」
            if trimmed.starts_with('-') {
                return Err(AppError::protocol("OpenCode 返回的额度数值无效。"));
            }
            trimmed.parse::<u128>().map_err(|_| {
                AppError::protocol(format!("OpenCode 返回的 {name} 不是有效数字。"))
            })
        }
        Value::Number(number) => {
            if let Some(unsigned) = number.as_u64() {
                return Ok(unsigned as u128);
            }
            // 负数 / 小数 / 超范围
            if number.as_f64().is_some_and(|value| value < 0.0) {
                return Err(AppError::protocol("OpenCode 返回的额度数值无效。"));
            }
            Err(AppError::protocol(format!(
                "OpenCode 返回的 {name} 超出可表示范围。"
            )))
        }
        _ => Err(AppError::protocol(format!(
            "OpenCode 返回的 {name} 类型无效。"
        ))),
    }
}

fn get_string(object: &serde_json::Map<String, Value>, name: &str) -> Option<String> {
    object
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_meter_json(limit: &str, used: &str) -> String {
        format!(
            r#"{{
              "product": "go",
              "access": {{
                "meters": {{
                  "fiveHour": {{ "limitMicroCents": {limit}, "usedMicroCents": {used} }},
                  "week": {{ "limitMicroCents": "3000000000", "usedMicroCents": "0" }},
                  "month": {{ "limitMicroCents": "6000000000", "usedMicroCents": "0" }}
                }}
              }}
            }}"#
        )
    }

    fn expect_kind(result: Result<UsageSnapshot, AppError>, expected: ErrorKind, name: &str) {
        match result {
            Ok(_) => panic!("断言失败：{name}，预期抛出错误"),
            Err(error) => assert_eq!(error.kind, expected, "断言失败：{name}"),
        }
    }

    // 原 TestParser
    #[test]
    fn parses_real_response_structure() {
        let snapshot = parse_status(SAMPLE_JSON, "2026-10-23T05:30:00Z").unwrap();
        assert_eq!(snapshot.product, "go");
        assert_eq!(snapshot.plan_name, "Go");
        assert_eq!(snapshot.payment_method_kind.as_deref(), Some("alipay"));
        assert_eq!(snapshot.five_hour.limit_usd, 12.0);
        assert!((snapshot.five_hour.used_usd - 0.88874915).abs() < 1e-9);
        assert_eq!(snapshot.five_hour.display_percent, 7);
        assert_eq!(snapshot.week.display_percent, 19);
        assert_eq!(snapshot.month.display_percent, 35);
        assert!((snapshot.five_hour.used_fraction - 0.0740624291).abs() < 1e-6);
        assert_eq!(
            snapshot.five_hour.resets_at.as_deref(),
            Some("2026-10-23T09:31:28.000Z")
        );
    }

    // 原 TestParserErrors
    #[test]
    fn empty_response_is_protocol_error() {
        expect_kind(parse_status("", "now"), ErrorKind::Protocol, "空响应");
    }

    #[test]
    fn invalid_json_is_protocol_error() {
        expect_kind(parse_status("{", "now"), ErrorKind::Protocol, "非法 JSON");
    }

    #[test]
    fn missing_access_is_not_subscribed() {
        expect_kind(
            parse_status(r#"{"product":"go"}"#, "now"),
            ErrorKind::NotSubscribed,
            "缺少 access",
        );
    }

    #[test]
    fn missing_meters_is_protocol_error() {
        expect_kind(
            parse_status(r#"{"access":{}}"#, "now"),
            ErrorKind::Protocol,
            "缺少 meters",
        );
    }

    #[test]
    fn zero_limit_is_protocol_error() {
        expect_kind(
            parse_status(&build_meter_json("\"0\"", "\"88874915\""), "now"),
            ErrorKind::Protocol,
            "额度为 0",
        );
    }

    #[test]
    fn negative_used_is_protocol_error() {
        expect_kind(
            parse_status(&build_meter_json("\"1200000000\"", "\"-1\""), "now"),
            ErrorKind::Protocol,
            "已用为负",
        );
    }

    #[test]
    fn oversized_limit_is_protocol_error() {
        expect_kind(
            parse_status(
                &build_meter_json(
                    "\"999999999999999999999999999999999999999999\"",
                    "\"88874915\"",
                ),
                "now",
            ),
            ErrorKind::Protocol,
            "金额超出范围",
        );
    }

    #[test]
    fn wrong_amount_type_is_protocol_error() {
        expect_kind(
            parse_status(&build_meter_json("{}", "\"88874915\""), "now"),
            ErrorKind::Protocol,
            "金额类型错误",
        );
    }

    #[test]
    fn non_numeric_amount_is_protocol_error() {
        expect_kind(
            parse_status(&build_meter_json("\"abc\"", "\"88874915\""), "now"),
            ErrorKind::Protocol,
            "金额不是数字",
        );
    }

    #[test]
    fn numeric_amounts_are_accepted() {
        let snapshot = parse_status(&build_meter_json("1200000000", "0"), "now").unwrap();
        assert_eq!(snapshot.five_hour.limit_micro_cents, 1_200_000_000);
        assert_eq!(snapshot.five_hour.used_micro_cents, 0);
    }

    #[test]
    fn missing_meter_window_is_protocol_error() {
        let json = r#"{
          "product": "go",
          "access": { "meters": {
            "fiveHour": { "limitMicroCents": "1", "usedMicroCents": "0" },
            "week": { "limitMicroCents": "1", "usedMicroCents": "0" }
          } }
        }"#;
        expect_kind(parse_status(json, "now"), ErrorKind::Protocol, "额度窗口不完整");
    }

    #[test]
    fn missing_amount_field_is_protocol_error() {
        let json = r#"{
          "access": { "meters": {
            "fiveHour": { "usedMicroCents": "0" },
            "week": { "limitMicroCents": "1", "usedMicroCents": "0" },
            "month": { "limitMicroCents": "1", "usedMicroCents": "0" }
          } }
        }"#;
        expect_kind(parse_status(json, "now"), ErrorKind::Protocol, "缺少 limitMicroCents");
    }

    #[test]
    fn plan_name_go_plus_is_mapped() {
        let json = SAMPLE_JSON.replace(r#""product": "go""#, r#""product": "go-plus""#);
        let snapshot = parse_status(&json, "now").unwrap();
        assert_eq!(snapshot.plan_name, "Go Plus");
    }

    /// 隐私要求：错误信息不能把原始 JSON 内容带出来。
    #[test]
    fn errors_do_not_leak_raw_payload() {
        let payload = r#"{"access": {"meters": {"fiveHour": {"limitMicroCents": "oc_sk_secret_1234567890"}}}}"#;
        let error = parse_status(payload, "now").unwrap_err();
        assert!(!error.message.contains("oc_sk_secret"));
    }
}
