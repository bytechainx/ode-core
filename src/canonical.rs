//! `ode-canonical-json-v1` 确定性规范化与 SHA-256 摘要。

use std::collections::BTreeMap;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::OdeError;

/// 规范化版本号（与元仓黄金向量 `ode-v2-core.golden.json` 对齐）。
pub const CANONICAL_VERSION: &str = "ode-canonical-json-v1";

/// 将 `serde_json::Value` 序列化为 `ode-canonical-json-v1` 紧凑确定性 JSON 字符串。
///
/// 规则：
/// - Object 键按 Unicode 标量值（codepoint）升序排列（Rust `BTreeMap<&str, _>` 天然为 UTF-8 / codepoint 序）；
/// - Array 严格保留原有顺序；
/// - 数值保留原始 JSON 表达（依赖 `serde_json` `arbitrary_precision`）。
///
/// # Errors
///
/// 当字符串键或值序列化为 JSON 失败时返回 [`OdeError::Canonicalization`]。
pub fn canonical_json(value: &Value) -> Result<String, OdeError> {
    let mut out = String::new();
    write_canonical(value, &mut out)?;
    Ok(out)
}

fn write_canonical(value: &Value, out: &mut String) -> Result<(), OdeError> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => {
            let encoded =
                serde_json::to_string(s).map_err(|e| OdeError::Canonicalization(e.to_string()))?;
            out.push_str(&encoded);
        }
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_canonical(item, out)?;
            }
            out.push(']');
        }
        Value::Object(map) => {
            let sorted: BTreeMap<&str, &Value> = map.iter().map(|(k, v)| (k.as_str(), v)).collect();
            out.push('{');
            for (idx, (k, v)) in sorted.into_iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                let encoded_key = serde_json::to_string(k)
                    .map_err(|e| OdeError::Canonicalization(e.to_string()))?;
                out.push_str(&encoded_key);
                out.push(':');
                write_canonical(v, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// 计算字节切片的小写 `sha256:<64 hex>` 摘要。
#[must_use]
pub fn sha256_prefixed(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(7 + 64);
    hex.push_str("sha256:");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

/// 计算任意 `serde_json::Value` 的规范化 SHA-256 摘要。
///
/// # Errors
///
/// 当内部 [`canonical_json`] 规范化序列化失败时返回 [`OdeError::Canonicalization`]。
pub fn canonical_sha256(value: &Value) -> Result<String, OdeError> {
    let encoded = canonical_json(value)?;
    Ok(sha256_prefixed(encoded.as_bytes()))
}
