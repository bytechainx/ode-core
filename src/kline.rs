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
    ///
    /// # Errors
    ///
    /// 当任一字段为空、包含首尾空白或分隔符 `|` 时返回 [`OdeError::InvalidSeriesKey`]。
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
    ///
    /// # Errors
    ///
    /// 当 [`C04SeriesKey::canonical_key`] 校验失败时返回 [`OdeError::InvalidSeriesKey`]。
    pub fn series_id(&self) -> Result<String, OdeError> {
        let key = self.canonical_key()?;
        Ok(sha256_prefixed(key.as_bytes()))
    }
}

/// Kline 生命周期运行态（仅 `Open` 与 `Closed`，禁止 `Closed -> Open` 重开）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum KlineLifecycleState {
    /// 窗口尚未闭合。
    Open,
    /// 窗口已闭合（终态，禁止重开为 `Open`）。
    Closed,
}

/// 闭合态重复或修订原因（用于 `Closed -> Closed` 受控幂等/修订流转）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TransitionReason {
    /// 幂等重复收盘推送。
    IdempotentDuplicate,
    /// 受治理的修订血缘记录。
    GovernedRevision,
}

/// 四态 `Finality` 独立维度（保留 `Unknown`，禁止折叠）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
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

/// v2 有符号毫秒时间戳允许的最小下界（`0000-01-01T00:00:00.000Z`）。
pub const MIN_SIGNED_EPOCH_MS: i64 = -62_167_219_200_000;

/// v2 有符号毫秒时间戳允许的最大上界（`9999-12-31T23:59:59.999Z`）。
pub const MAX_SIGNED_EPOCH_MS: i64 = 253_402_300_799_999;

/// v2 有符号纳秒时间戳允许的最小下界（毫秒对齐并排除 `i64::MIN` 溢出隐患，`1677-09-21T00:12:43.146Z`）。
pub const MIN_SIGNED_UNIX_NS: i64 = -9_223_372_036_854_000_000;

/// v2 有符号纳秒时间戳允许的最大上界（与下界对称，`2262-04-11T23:47:16.854Z`）。
pub const MAX_SIGNED_UNIX_NS: i64 = 9_223_372_036_854_000_000;

/// v2 显式版本化的有符号 Unix 毫秒时间戳校验（允许 1970 年前合法负 epoch，拒绝越界值）。
///
/// # Errors
///
/// 当 `epoch_ms` 超出 `[MIN_SIGNED_EPOCH_MS, MAX_SIGNED_EPOCH_MS]` 时返回 [`BoundaryViolation`]。
pub fn validate_signed_epoch_ms(epoch_ms: i64) -> Result<(), BoundaryViolation> {
    if (MIN_SIGNED_EPOCH_MS..=MAX_SIGNED_EPOCH_MS).contains(&epoch_ms) {
        Ok(())
    } else {
        Err(BoundaryViolation {
            rule_id: "signed-epoch-ms-v2",
            detail: format!(
                "signed epoch_ms {epoch_ms} out of bounds [{MIN_SIGNED_EPOCH_MS}, {MAX_SIGNED_EPOCH_MS}]"
            ),
        })
    }
}

/// v2 显式版本化的有符号 Unix 纳秒时间戳校验（允许 1970 年前合法负 epoch，拒绝越界值与 `i64::MIN`/`i64::MAX`）。
///
/// # Errors
///
/// 当 `unix_ns` 超出 `[MIN_SIGNED_UNIX_NS, MAX_SIGNED_UNIX_NS]` 时返回 [`BoundaryViolation`]。
pub fn validate_signed_unix_ns(unix_ns: i64) -> Result<(), BoundaryViolation> {
    if (MIN_SIGNED_UNIX_NS..=MAX_SIGNED_UNIX_NS).contains(&unix_ns) {
        Ok(())
    } else {
        Err(BoundaryViolation {
            rule_id: "signed-unix-ns-v2",
            detail: format!(
                "signed unix_ns {unix_ns} out of bounds [{MIN_SIGNED_UNIX_NS}, {MAX_SIGNED_UNIX_NS}]"
            ),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EpochWindowPolicy {
    NonNegativeV1,
    SignedV2,
}

/// 校验 Kline 运行边界全部核心不变量（v1 合同：非负 epoch、C-04 身份、半开窗口、状态迁移守卫与 6 条 OHLC/Volume 不变量）。
///
/// 返回 `Ok(())` 表示全部通过；返回 `Err(violations)` 包含该事件触发的全部违例（调用方按每事件计 1 次拒绝）。
///
/// # Errors
///
/// 当 C-04 系列键、半开时间窗口、状态迁移或任一条 OHLC/Volume 精确十进制不变量被违反时，
/// 返回包含全部违例项的 `Vec<BoundaryViolation>`。
pub fn validate_kline_boundary(
    sample: &KlineBoundarySample<'_>,
) -> Result<(), Vec<BoundaryViolation>> {
    validate_kline_boundary_with_policy(sample, EpochWindowPolicy::NonNegativeV1)
}

/// 校验 Kline 运行边界全部核心不变量（v2 合同：允许合法负 epoch 历史窗口并校验有符号毫秒上下界）。
///
/// 其余 C-04 身份、半开窗口 `open_time_ms < close_time_exclusive_ms`、状态迁移守卫与 6 条 OHLC/Volume 不变量与 v1 一致。
///
/// # Errors
///
/// 当有符号时间戳越界，或 C-04 系列键、半开时间窗口、状态迁移、任一条 OHLC/Volume 精确十进制不变量被违反时，
/// 返回包含全部违例项的 `Vec<BoundaryViolation>`。
pub fn validate_kline_boundary_v2(
    sample: &KlineBoundarySample<'_>,
) -> Result<(), Vec<BoundaryViolation>> {
    validate_kline_boundary_with_policy(sample, EpochWindowPolicy::SignedV2)
}

fn validate_kline_boundary_with_policy(
    sample: &KlineBoundarySample<'_>,
    policy: EpochWindowPolicy,
) -> Result<(), Vec<BoundaryViolation>> {
    let mut violations = Vec::new();

    if let Err(err) = sample.series_key.canonical_key() {
        violations.push(BoundaryViolation {
            rule_id: "c04-series-key",
            detail: err.to_string(),
        });
    }

    match policy {
        EpochWindowPolicy::NonNegativeV1 => {
            if sample.open_time_ms < 0 || sample.close_time_exclusive_ms <= sample.open_time_ms {
                violations.push(BoundaryViolation {
                    rule_id: "window-half-open",
                    detail: format!(
                        "invalid half-open window [{}, {})",
                        sample.open_time_ms, sample.close_time_exclusive_ms
                    ),
                });
            }
        }
        EpochWindowPolicy::SignedV2 => {
            for ts in [
                sample.open_time_ms,
                sample.close_time_exclusive_ms,
                sample.available_at_ms,
            ] {
                if let Err(violation) = validate_signed_epoch_ms(ts) {
                    violations.push(violation);
                }
            }
            if sample.close_time_exclusive_ms <= sample.open_time_ms {
                violations.push(BoundaryViolation {
                    rule_id: "window-half-open",
                    detail: format!(
                        "invalid half-open window [{}, {})",
                        sample.open_time_ms, sample.close_time_exclusive_ms
                    ),
                });
            }
        }
    }

    // 状态迁移与时间守卫（对齐 runtime-observability.mjs permittedTransition）
    let transition_ok = match (sample.prev_state, sample.state) {
        (None | Some(KlineLifecycleState::Open), KlineLifecycleState::Open) => {
            sample.available_at_ms < sample.close_time_exclusive_ms
        }
        (None | Some(KlineLifecycleState::Open), KlineLifecycleState::Closed) => {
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
        (Ok(open_px), Ok(high_px), Ok(low_px), Ok(close_px), Ok(vol)) => {
            if low_px > open_px {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:low-open",
                    detail: "low must be <= open".to_owned(),
                });
            }
            if low_px > close_px {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:low-close",
                    detail: "low must be <= close".to_owned(),
                });
            }
            if high_px < open_px {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:high-open",
                    detail: "high must be >= open".to_owned(),
                });
            }
            if high_px < close_px {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:high-close",
                    detail: "high must be >= close".to_owned(),
                });
            }
            if high_px < low_px {
                violations.push(BoundaryViolation {
                    rule_id: "urn:zonecnh:crypto-market-data:kline:high-low",
                    detail: "high must be >= low".to_owned(),
                });
            }
            if vol.is_negative() {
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

#[cfg(test)]
mod tests {
    use super::{
        validate_kline_boundary, validate_kline_boundary_v2, validate_signed_epoch_ms,
        validate_signed_unix_ns, C04SeriesKey, FinalityKind, KlineBoundarySample,
        KlineLifecycleState, MAX_SIGNED_EPOCH_MS, MAX_SIGNED_UNIX_NS, MIN_SIGNED_EPOCH_MS,
        MIN_SIGNED_UNIX_NS,
    };

    fn sample_key() -> C04SeriesKey {
        C04SeriesKey {
            venue_id: "binance".to_owned(),
            market_type: "spot".to_owned(),
            instrument_id: "BTCUSDT".to_owned(),
            interval: "1m".to_owned(),
            price_kind: "last".to_owned(),
            currency_basis: "quote".to_owned(),
            session_calendar: "24x7_utc".to_owned(),
        }
    }

    fn sample_kline(
        key: &C04SeriesKey,
        open_time_ms: i64,
        close_time_exclusive_ms: i64,
        available_at_ms: i64,
        state: KlineLifecycleState,
    ) -> KlineBoundarySample<'_> {
        KlineBoundarySample {
            series_key: key,
            open_time_ms,
            close_time_exclusive_ms,
            available_at_ms,
            state,
            prev_state: None,
            transition_reason: None,
            finality: FinalityKind::Provisional,
            open: "100.0",
            high: "105.0",
            low: "99.5",
            close: "102.0",
            volume: "10.0",
        }
    }

    #[test]
    fn v1_kline_boundary_still_rejects_negative_epoch() {
        let key = sample_key();
        let negative_sample = sample_kline(&key, -60_000, 0, -30_000, KlineLifecycleState::Open);
        let errs = validate_kline_boundary(&negative_sample)
            .expect_err("v1 contract must keep rejecting negative open_time_ms");
        assert!(errs.iter().any(|v| v.rule_id == "window-half-open"));
    }

    #[test]
    fn signed_epoch_ms_accepts_negative_and_bounds_and_rejects_out_of_range() {
        for valid in [
            MIN_SIGNED_EPOCH_MS,
            -2_208_988_800_000,
            -1_000,
            -1,
            0,
            1_735_689_600_000,
            MAX_SIGNED_EPOCH_MS,
        ] {
            assert!(
                validate_signed_epoch_ms(valid).is_ok(),
                "expected valid signed epoch_ms={valid}"
            );
        }

        for invalid in [
            i64::MIN,
            MIN_SIGNED_EPOCH_MS - 1,
            MAX_SIGNED_EPOCH_MS + 1,
            i64::MAX,
        ] {
            let err = validate_signed_epoch_ms(invalid)
                .expect_err("out-of-bounds signed epoch_ms must fail");
            assert_eq!(err.rule_id, "signed-epoch-ms-v2");
        }
    }

    #[test]
    fn signed_unix_ns_accepts_negative_and_bounds_and_rejects_out_of_range() {
        for valid in [
            MIN_SIGNED_UNIX_NS,
            -2_208_988_800_000_000_000,
            -1_000_000_000,
            -1,
            0,
            1_735_689_600_000_000_000,
            MAX_SIGNED_UNIX_NS,
        ] {
            assert!(
                validate_signed_unix_ns(valid).is_ok(),
                "expected valid signed unix_ns={valid}"
            );
        }

        for invalid in [
            i64::MIN,
            MIN_SIGNED_UNIX_NS - 1,
            MAX_SIGNED_UNIX_NS + 1,
            i64::MAX,
        ] {
            let err = validate_signed_unix_ns(invalid)
                .expect_err("out-of-bounds signed unix_ns must fail");
            assert_eq!(err.rule_id, "signed-unix-ns-v2");
        }
    }

    #[test]
    fn v2_kline_boundary_accepts_negative_epoch_and_rejects_out_of_bounds() {
        let key = sample_key();
        let valid_open = sample_kline(&key, -60_000, 0, -30_000, KlineLifecycleState::Open);
        assert!(validate_kline_boundary_v2(&valid_open).is_ok());

        let valid_closed = sample_kline(
            &key,
            -2_208_988_800_000,
            -2_208_988_740_000,
            -2_208_988_740_000,
            KlineLifecycleState::Closed,
        );
        assert!(validate_kline_boundary_v2(&valid_closed).is_ok());

        let inverted_window = sample_kline(&key, -1_000, -1_000, -2_000, KlineLifecycleState::Open);
        let errs =
            validate_kline_boundary_v2(&inverted_window).expect_err("empty window must fail");
        assert!(errs.iter().any(|v| v.rule_id == "window-half-open"));

        let out_of_bounds = sample_kline(
            &key,
            MIN_SIGNED_EPOCH_MS - 1,
            0,
            -1_000,
            KlineLifecycleState::Open,
        );
        let errs = validate_kline_boundary_v2(&out_of_bounds)
            .expect_err("out-of-bounds signed epoch must fail");
        assert!(errs.iter().any(|v| v.rule_id == "signed-epoch-ms-v2"));
    }
}
