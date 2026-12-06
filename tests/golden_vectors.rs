//! Cross-language golden vector and runtime boundary conformance tests for `ode-core`.
#![allow(clippy::expect_used)]
use std::collections::BTreeMap;

use ode_core::ast::{evaluate_predicate, EvalBudget, EvalStatus, FieldSpec};
use ode_core::canonical::{canonical_json, sha256_prefixed, CANONICAL_VERSION};
use ode_core::kline::{
    validate_kline_boundary, C04SeriesKey, FinalityKind, KlineBoundarySample, KlineLifecycleState,
    TransitionReason,
};
use ode_core::lock::SemanticLockPin;
use serde::Deserialize;
use serde_json::Value;

const GOLDEN_JSON: &str = include_str!("fixtures/ode-v2-core.golden.json");

#[derive(Deserialize)]
struct GoldenFile {
    canonical_version: String,
    canonical_vectors: Vec<CanonicalVector>,
    ast_vectors: Vec<AstVector>,
}

#[derive(Deserialize)]
struct CanonicalVector {
    id: String,
    input: Value,
    expected_canonical: String,
    expected_sha256: Option<String>,
}

#[derive(Deserialize)]
struct AstVector {
    id: String,
    predicate: Value,
    fields: BTreeMap<String, FieldSpec>,
    row: serde_json::Map<String, Value>,
    expected_status: EvalStatus,
}

#[test]
fn golden_canonical_vectors_match_byte_for_byte() {
    let golden: GoldenFile = serde_json::from_str(GOLDEN_JSON).expect("valid golden json");
    assert_eq!(golden.canonical_version, CANONICAL_VERSION);
    assert!(golden.canonical_vectors.len() >= 4);

    for vec in golden.canonical_vectors {
        let actual = canonical_json(&vec.input).expect("canonicalize succeeds");
        assert_eq!(actual, vec.expected_canonical, "vector {}", vec.id);
        if let Some(expected_hash) = vec.expected_sha256 {
            let actual_hash = sha256_prefixed(actual.as_bytes());
            assert_eq!(actual_hash, expected_hash, "sha256 vector {}", vec.id);
        }
    }
}

#[test]
fn golden_ast_vectors_match_five_state_semantics() {
    let golden: GoldenFile = serde_json::from_str(GOLDEN_JSON).expect("valid golden json");
    assert!(golden.ast_vectors.len() >= 8);

    for vec in golden.ast_vectors {
        let outcome =
            evaluate_predicate(&vec.predicate, &vec.fields, &vec.row, EvalBudget::default());
        assert_eq!(
            outcome.status, vec.expected_status,
            "ast vector {} (reason={:?})",
            vec.id, outcome.reason
        );
    }
}

#[test]
fn kline_boundary_and_c04_identity_invariants() {
    let last_key = C04SeriesKey {
        venue_id: "binance".to_owned(),
        market_type: "spot".to_owned(),
        instrument_id: "BTCUSDT".to_owned(),
        interval: "1m".to_owned(),
        price_kind: "last".to_owned(),
        currency_basis: "quote".to_owned(),
        session_calendar: "24x7_utc".to_owned(),
    };
    let mark_key = C04SeriesKey {
        price_kind: "mark".to_owned(),
        ..last_key.clone()
    };
    assert_ne!(
        last_key.series_id().expect("last series_id"),
        mark_key.series_id().expect("mark series_id")
    );

    let valid_open = KlineBoundarySample {
        series_key: &last_key,
        open_time_ms: 1_735_689_600_000,
        close_time_exclusive_ms: 1_735_689_660_000,
        available_at_ms: 1_735_689_630_000,
        state: KlineLifecycleState::Open,
        prev_state: None,
        transition_reason: None,
        finality: FinalityKind::Provisional,
        open: "95000.0",
        high: "95100.0",
        low: "94950.0",
        close: "95050.0",
        volume: "12.5",
    };
    assert!(validate_kline_boundary(&valid_open).is_ok());

    // Reopen CLOSED -> OPEN must be rejected
    let illegal_reopen = KlineBoundarySample {
        prev_state: Some(KlineLifecycleState::Closed),
        state: KlineLifecycleState::Open,
        ..valid_open.clone()
    };
    let errs = validate_kline_boundary(&illegal_reopen).expect_err("reopen must fail");
    assert!(errs.iter().any(|v| v.rule_id == "state-transition"));

    // Governed CLOSED -> CLOSED idempotent duplicate must pass
    let idempotent_closed = KlineBoundarySample {
        prev_state: Some(KlineLifecycleState::Closed),
        state: KlineLifecycleState::Closed,
        available_at_ms: 1_735_689_665_000,
        transition_reason: Some(TransitionReason::IdempotentDuplicate),
        finality: FinalityKind::NativeFinal,
        ..valid_open.clone()
    };
    assert!(validate_kline_boundary(&idempotent_closed).is_ok());

    // Negative volume & high < open must fail with exact rule IDs
    let bad_ohlcv = KlineBoundarySample {
        high: "94000.0",
        volume: "-0.1",
        ..valid_open
    };
    let ohlcv_errs = validate_kline_boundary(&bad_ohlcv).expect_err("bad ohlcv must fail");
    assert!(ohlcv_errs
        .iter()
        .any(|v| v.rule_id == "urn:zonecnh:crypto-market-data:kline:high-open"));
    assert!(ohlcv_errs
        .iter()
        .any(|v| v.rule_id == "urn:zonecnh:crypto-market-data:kline:volume-nonnegative"));
}

#[test]
fn semantic_lock_pin_rejects_latest_and_digest_drift() {
    let valid_pin = SemanticLockPin {
        domain: "crypto_market_data".to_owned(),
        version: "1.1.0".to_owned(),
        lock_digest: format!("sha256:{}", "a".repeat(64)),
        canonical_semantic_digest: format!("sha256:{}", "b".repeat(64)),
    };
    assert!(valid_pin.verify_lock_digest(&valid_pin.lock_digest).is_ok());
    assert!(valid_pin
        .verify_lock_digest(&format!("sha256:{}", "c".repeat(64)))
        .is_err());

    let latest_pin = SemanticLockPin {
        version: "latest".to_owned(),
        ..valid_pin
    };
    assert!(latest_pin.validate_format().is_err());
}
