//! Binance Spot Kline 试点 C-04 七字段身份、四态 `Finality` 与 6 条运行边界不变量。

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::canonical::sha256_prefixed;
use crate::decimal::ExactDecimal;
use crate::OdeError;

/// C-04 七字段规范系列键（禁止裸 `symbol` 碰撞）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct C04SeriesKey {
    /// 交易所/场馆标识（如 `binance`）。
    pub venue_id: String,
    /// 市场类别（如 `spot`、`usdm`）。
    pub market_type: String,
    /// 标准化标的标识（如 `BTCUSDT`）。
    pub instrument_id: String,
    /// 周期（如 `1m`）。
    pub interval: String,
    /// 价格口径（`last` / `mark` / `index`）。
    pub price_kind: String,
    /// 计价基础（如 `quote`）。
    pub currency_basis: String,
    /// 交易日历（如 `24x7_utc`）。
    pub session_calendar: String,
}

impl C04SeriesKey {
    /// 校验七字段非空且不含分隔符 `|`，返回规范系列键字符串。
    pub fn canonical_key(&self) -> Result<String, OdeError> {
        let parts = [
            ("venue_id", self.venue_id.as_str()),
            ("market_type", self.market_type.as_str()),
            ("instrument_id", self.instrument_id.as_str()),
            ("interval", self.interval.as_str()),
            ("price_kind", self.price_kind.as_str()),
            ("currency_basis", self.currency_basis.as_str()),
            ("session_calendar", self.session_calendar.as_str()),
        ];
        for (name, val) in parts {
            let t = val.trim();
            if t.is_empty() || t != val || val.contains('|') {
                return Err(OdeError::InvalidSeriesKey(format!(
                    "field '{name}' must be non-empty trimmed token without '|'"
                )));
            }
        }
        Ok(format!(
            "{}|{}|{}|{}|{}|{}|{}",
            self.venue_id,
            self.market_type,
            self.instrument_id,
            self.interval,
            self.price_kind,
            self.currency_basis,
            self.session_calendar
        ))
    }

    /// 派生确定性 `series_id`（`sha256:<64 hex>`）。
    pub fn series_id(&self) -> Result<String, OdeError> {
        let key = self.canonical_key()?;
        Ok(sha256_prefixed(key.as_bytes()))
    }
}

/// Kline 生命周期运行态（仅 `Open` 与 `Closed`，禁止 `Closed -> Open` 重开）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KlineLifecycleState {
    /// 窗口尚未闭合。
    Open,
    /// 窗口已闭合（终态，禁止重开为 `Open`）。
    Closed,
}

/// 闭合态重复或修订原因（用于 `Closed -> Closed` 受控幂等/修订流转）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionReason {
    /// 幂等重复收盘推送。
    IdempotentDuplicate,
    /// 受治理的修订血缘记录。
    GovernedRevision,
}

/// 四态 `Finality` 独立维度（保留 `Unknown`，禁止折叠）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinalityKind {
    /// 交易所原生终态。
    NativeFinal,
    /// 按固定策略闭合。
    ClosedByPolicy,
    /// 临时观察。
    Provisional,
    /// 终态资格未知（不得静默折叠为已最终化）。
    Unknown,
}

/// 运行边界校验的 Kline 样本输入（热路径零全图查询）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KlineBoundarySample<'a> {
    /// C-04 七字段身份。
    pub series_key: &'a C04SeriesKey,
    /// 半开窗口起点（UTC 毫秒）。
    pub open_time_ms: i64,
    /// 半开窗口终点（独占，UTC 毫秒，须严格大于 `open_time_ms`）。
    pub close_time_exclusive_ms: i64,
    /// 观察可用时刻（UTC 毫秒）。
    pub available_at_ms: i64,
    /// 当前状态。
    pub state: KlineLifecycleState,
    /// 同一根 Kline 的前序状态（若有）。
    pub prev_state: Option<KlineLifecycleState>,
    /// `Closed -> Closed` 受控流转原因（若有）。
    pub transition_reason: Option<TransitionReason>,
    /// 四态终态维度。
    pub finality: FinalityKind,
    /// 开盘价（精确十进制字符串）。
    pub open: &'a str,
    /// 最高价（精确十进制字符串）。
    pub high: &'a str,
    /// 最低价（精确十进制字符串）。
    pub low: &'a str,
    /// 收盘价（精确十进制字符串）。
    pub close: &'a str,
    /// 成交量（精确十进制字符串，须 `>= 0`）。
    pub volume: &'a str,
}

/// 单条运行边界违例。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryViolation {
    /// 规则标识（与元仓 `invariants.json` 一致）。
    pub rule_id: &'static str,
    /// 违例说明。
    pub detail: String,
}

/// 校验 Kline 运行边界全部核心不变量（C-04 身份、半开窗口、状态迁移守卫与 6 条 OHLC/Volume 不变量）。
///
/// 返回 `Ok(())` 表示全部通过；返回 `Err(violations)` 包含该事件触发的全部违例（调用方按每事件计 1 次拒绝）。
pub fn validate_kline_boundary(
    sample: &KlineBoundarySample<'_>,
) -> Result<(), Vec<BoundaryViolation>> {
    let mut violations = Vec::new();

    if let Err(err) = sample.series_key.canonical_key() {
        violations.push(BoundaryViolation {
            rule_id: "c04-series-key",
            detail: err.to_string(),
        });
    }

    if sample.open_time_ms < 0 || sample.close_time_exclusive_ms <= sample.open_time_ms {
        violations.push(BoundaryViolation {
            rule_id: "window-half-open",
            detail: format!(
                "invalid half-open window [{}, {})",
                sample.open_time_ms, sample.close_time_exclusive_ms
            ),
        });
    }

    // 状态迁移与时间守卫（对齐 runtime-observability.mjs permittedTransition）
    let transition_ok = match (sample.prev_state, sample.state) {
        (None, KlineLifecycleState::Open) => {
            sample.available_at_ms < sample.close_time_exclusive_ms
        }
        (None, KlineLifecycleState::Closed) => {
            sample.available_at_ms >= sample.close_time_exclusive_ms
        }
        (Some(KlineLifecycleState::Open), KlineLifecycleState::Open) => {
            sample.available_at_ms < sample.close_time_exclusive_ms
        }
        (Some(KlineLifecycleState::Open), KlineLifecycleState::Closed) => {
            sample.available_at_ms >= sample.close_time_exclusive_ms
        }
        (Some(KlineLifecycleState::Closed), KlineLifecycleState::Closed) => matches!(
            sample.transition_reason,
            Some(TransitionReason::IdempotentDuplicate | TransitionReason::GovernedRevision)
        ),
        (Some(KlineLifecycleState::Closed), KlineLifecycleState::Open) => false,
    };
    if !transition_ok {
        violations.push(BoundaryViolation {
            rule_id: "state-transition",
            detail: format!(
                "disallowed transition {:?} -> {:?} at available_at_ms={}",
                sample.prev_state, sample.state, sample.available_at_ms
            ),
        });
    }

    // 6 条 OHLC/Volume 精确十进制不变量
    let open = ExactDecimal::from_str(sample.open);
    let high = ExactDecimal::from_str(sample.high);
    let low = ExactDecimal::from_str(sample.low);
    let close = ExactDecimal::from_str(sample.close);
    let volume = ExactDecimal::from_str(sample.volume);

    match (open, high, low, close, volume) {
        (Ok(o), Ok(h), Ok(l), Ok(c), Ok(v)) => {
            if l > o {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:low-open",
                    detail: "low must be <= open".to_owned(),
                });
            }
            if l > c {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:low-close",
                    detail: "low must be <= close".to_owned(),
                });
            }
            if h < o {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:high-open",
                    detail: "high must be >= open".to_owned(),
                });
            }
            if h < c {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:high-close",
                    detail: "high must be >= close".to_owned(),
                });
            }
            if h < l {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:high-low",
                    detail: "high must be >= low".to_owned(),
                });
            }
            if v.is_negative() {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:volume-nonnegative",
                    detail: "volume must be >= 0".to_owned(),
                });
            }
        }
        _ => {
            violations.push(BoundaryViolation {
                rule_id: "decimal-format",
                detail: "open/high/low/close/volume must be valid exact decimal strings".to_owned(),
            });
        }
    }

    if violations.is_empty() {
        Ok(())
    } else {
        Err(violations)
    }
}
