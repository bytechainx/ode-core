//! 五态类型化规则 AST 求值器（Kleene 三值逻辑 + 严格类型与单位 + 资源预算）。

use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::decimal::ExactDecimal;

/// 五态规则求值结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum EvalStatus {
    /// 规则通过。
    Pass,
    /// 规则失败。
    Fail,
    /// 缺失输入导致未知（不可折叠为通过或失败）。
    Unknown,
    /// 类型、单位、操作符、预算或格式错误。
    Error,
    /// 经显式授权的不适用。
    NotApplicable,
}

/// 字段类型与单位声明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldSpec {
    /// 类型名：`decimal`、`int`、`string`、`bool`、`timestamp_ms`。
    #[serde(rename = "type")]
    pub field_type: String,
    /// 可选物理/金融单位（如 `quote/base`、`base`）。
    #[serde(default)]
    pub unit: Option<String>,
}

/// AST 求值资源预算。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvalBudget {
    /// 允许的最大嵌套深度。
    pub max_depth: usize,
    /// 允许的最大节点求值次数。
    pub max_ops: usize,
}

impl Default for EvalBudget {
    fn default() -> Self {
        Self {
            max_depth: 32,
            max_ops: 256,
        }
    }
}

/// 求值输出。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvalOutcome {
    /// 五态结果。
    pub status: EvalStatus,
    /// 可选诊断说明（仅 `Error`/`Unknown`/`Fail` 时附带）。
    pub reason: Option<String>,
}

impl EvalOutcome {
    fn ok(status: EvalStatus) -> Self {
        Self {
            status,
            reason: None,
        }
    }

    fn err(reason: impl Into<String>) -> Self {
        Self {
            status: EvalStatus::Error,
            reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TypedValue {
    Decimal(ExactDecimal),
    Int(i64),
    String(String),
    Bool(bool),
    TimestampMs(i64),
}

impl TypedValue {
    fn type_name(&self) -> &'static str {
        match self {
            Self::Decimal(_) => "decimal",
            Self::Int(_) => "int",
            Self::String(_) => "string",
            Self::Bool(_) => "bool",
            Self::TimestampMs(_) => "timestamp_ms",
        }
    }

    fn cmp_ordered(&self, other: &Self) -> Option<std::cmp::Ordering> {
        match (self, other) {
            (Self::Decimal(a), Self::Decimal(b)) => Some(a.cmp(b)),
            (Self::Int(a), Self::Int(b)) | (Self::TimestampMs(a), Self::TimestampMs(b)) => {
                Some(a.cmp(b))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
enum Operand {
    Missing,
    Value {
        value: TypedValue,
        unit: Option<String>,
    },
}

struct EvalCtx<'a> {
    fields: &'a BTreeMap<String, FieldSpec>,
    row: &'a serde_json::Map<String, Value>,
    budget: EvalBudget,
    ops: usize,
}

impl EvalCtx<'_> {
    fn tick(&mut self, depth: usize) -> Result<(), String> {
        self.ops += 1;
        if depth > self.budget.max_depth {
            return Err(format!(
                "AST depth exceeds budget {}",
                self.budget.max_depth
            ));
        }
        if self.ops > self.budget.max_ops {
            return Err(format!("AST ops exceed budget {}", self.budget.max_ops));
        }
        Ok(())
    }

    fn resolve_operand(&self, node: &Value) -> Result<Operand, String> {
        let obj = node
            .as_object()
            .ok_or_else(|| "AST operand must be a JSON object".to_owned())?;
        if let Some(ref_val) = obj.get("ref") {
            let field_name = ref_val
                .as_str()
                .ok_or_else(|| "operand.ref must be string".to_owned())?;
            let spec = self
                .fields
                .get(field_name)
                .ok_or_else(|| format!("unknown field reference '{field_name}'"))?;
            let raw = match self.row.get(field_name) {
                None | Some(Value::Null) => return Ok(Operand::Missing),
                Some(v) => v,
            };
            let typed = parse_typed_value(raw, &spec.field_type)?;
            return Ok(Operand::Value {
                value: typed,
                unit: spec.unit.clone(),
            });
        }
        if let Some(dec_val) = obj.get("decimal") {
            let raw = dec_val
                .as_str()
                .ok_or_else(|| "decimal literal must be string".to_owned())?;
            let parsed = ExactDecimal::from_str(raw).map_err(|e| e.to_string())?;
            let unit = obj
                .get("unit")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            return Ok(Operand::Value {
                value: TypedValue::Decimal(parsed),
                unit,
            });
        }
        if let Some(int_val) = obj.get("int") {
            let n = parse_safe_int(int_val)?;
            let unit = obj
                .get("unit")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .or_else(|| Some("count".to_owned()));
            return Ok(Operand::Value {
                value: TypedValue::Int(n),
                unit,
            });
        }
        if let Some(str_val) = obj.get("string") {
            let s = str_val
                .as_str()
                .ok_or_else(|| "string literal must be string".to_owned())?;
            let unit = obj
                .get("unit")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .or_else(|| Some("text".to_owned()));
            return Ok(Operand::Value {
                value: TypedValue::String(s.to_owned()),
                unit,
            });
        }
        if let Some(bool_val) = obj.get("bool") {
            let b = bool_val
                .as_bool()
                .ok_or_else(|| "bool literal must be boolean".to_owned())?;
            let unit = obj
                .get("unit")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .or_else(|| Some("bool".to_owned()));
            return Ok(Operand::Value {
                value: TypedValue::Bool(b),
                unit,
            });
        }
        Err("unsupported AST operand shape".to_owned())
    }

    fn eval(&mut self, node: &Value, depth: usize) -> EvalOutcome {
        if let Err(msg) = self.tick(depth) {
            return EvalOutcome::err(msg);
        }
        let Some(obj) = node.as_object() else {
            return EvalOutcome::err("AST node must be a JSON object");
        };
        let Some(op) = obj.get("op").and_then(Value::as_str) else {
            return EvalOutcome::err("AST node missing string 'op'");
        };
        match op {
            "and" => self.eval_and(obj, depth),
            "or" => self.eval_or(obj, depth),
            "not" => self.eval_not(obj, depth),
            "eq" | "neq" | "gt" | "gte" | "lt" | "lte" => self.eval_compare(op, obj),
            "in" => self.eval_in(obj),
            other => EvalOutcome::err(format!("forbidden or unknown operator '{other}'")),
        }
    }

    fn eval_and(&mut self, obj: &serde_json::Map<String, Value>, depth: usize) -> EvalOutcome {
        let Some(args) = obj.get("args").and_then(Value::as_array) else {
            return EvalOutcome::err("'and' requires non-empty 'args' array");
        };
        if args.is_empty() {
            return EvalOutcome::err("'and' requires non-empty 'args' array");
        }
        let mut saw_fail = false;
        let mut saw_unknown = false;
        for arg in args {
            let out = self.eval(arg, depth + 1);
            match out.status {
                EvalStatus::Error => return out,
                EvalStatus::Fail => saw_fail = true,
                EvalStatus::Unknown => saw_unknown = true,
                EvalStatus::Pass | EvalStatus::NotApplicable => {}
            }
        }
        if saw_fail {
            EvalOutcome::ok(EvalStatus::Fail)
        } else if saw_unknown {
            EvalOutcome::ok(EvalStatus::Unknown)
        } else {
            EvalOutcome::ok(EvalStatus::Pass)
        }
    }

    fn eval_or(&mut self, obj: &serde_json::Map<String, Value>, depth: usize) -> EvalOutcome {
        let Some(args) = obj.get("args").and_then(Value::as_array) else {
            return EvalOutcome::err("'or' requires non-empty 'args' array");
        };
        if args.is_empty() {
            return EvalOutcome::err("'or' requires non-empty 'args' array");
        }
        let mut saw_pass = false;
        let mut saw_unknown = false;
        for arg in args {
            let out = self.eval(arg, depth + 1);
            match out.status {
                EvalStatus::Error => return out,
                EvalStatus::Pass => saw_pass = true,
                EvalStatus::Unknown => saw_unknown = true,
                EvalStatus::Fail | EvalStatus::NotApplicable => {}
            }
        }
        if saw_pass {
            EvalOutcome::ok(EvalStatus::Pass)
        } else if saw_unknown {
            EvalOutcome::ok(EvalStatus::Unknown)
        } else {
            EvalOutcome::ok(EvalStatus::Fail)
        }
    }

    fn eval_not(&mut self, obj: &serde_json::Map<String, Value>, depth: usize) -> EvalOutcome {
        let Some(arg) = obj.get("arg") else {
            return EvalOutcome::err("'not' requires 'arg'");
        };
        let out = self.eval(arg, depth + 1);
        match out.status {
            EvalStatus::Pass => EvalOutcome::ok(EvalStatus::Fail),
            EvalStatus::Fail => EvalOutcome::ok(EvalStatus::Pass),
            EvalStatus::Unknown => EvalOutcome::ok(EvalStatus::Unknown),
            EvalStatus::Error => out,
            EvalStatus::NotApplicable => EvalOutcome::ok(EvalStatus::NotApplicable),
        }
    }

    fn eval_compare(&self, op: &str, obj: &serde_json::Map<String, Value>) -> EvalOutcome {
        let (Some(left_node), Some(right_node)) = (obj.get("left"), obj.get("right")) else {
            return EvalOutcome::err(format!("'{op}' requires 'left' and 'right'"));
        };
        let left = match self.resolve_operand(left_node) {
            Ok(v) => v,
            Err(e) => return EvalOutcome::err(e),
        };
        let right = match self.resolve_operand(right_node) {
            Ok(v) => v,
            Err(e) => return EvalOutcome::err(e),
        };
        match (left, right) {
            (Operand::Missing, _) | (_, Operand::Missing) => EvalOutcome::ok(EvalStatus::Unknown),
            (
                Operand::Value {
                    value: lv,
                    unit: lu,
                },
                Operand::Value {
                    value: rv,
                    unit: ru,
                },
            ) => {
                if lv.type_name() != rv.type_name() {
                    return EvalOutcome::err(format!(
                        "type mismatch: {} vs {}",
                        lv.type_name(),
                        rv.type_name()
                    ));
                }
                if lu != ru {
                    return EvalOutcome::err(format!("unit mismatch: {lu:?} vs {ru:?}"));
                }
                let passed = match op {
                    "eq" => lv == rv,
                    "neq" => lv != rv,
                    "gt" | "gte" | "lt" | "lte" => {
                        let Some(ord) = lv.cmp_ordered(&rv) else {
                            return EvalOutcome::err(format!(
                                "ordered comparison not supported for type {}",
                                lv.type_name()
                            ));
                        };
                        match op {
                            "gt" => ord.is_gt(),
                            "gte" => ord.is_ge(),
                            "lt" => ord.is_lt(),
                            "lte" => ord.is_le(),
                            _ => false,
                        }
                    }
                    _ => false,
                };
                EvalOutcome::ok(if passed {
                    EvalStatus::Pass
                } else {
                    EvalStatus::Fail
                })
            }
        }
    }

    fn eval_in(&self, obj: &serde_json::Map<String, Value>) -> EvalOutcome {
        let (Some(left_node), Some(set_node)) =
            (obj.get("left"), obj.get("right").and_then(Value::as_array))
        else {
            return EvalOutcome::err("'in' requires 'left' and array 'right'");
        };
        let left = match self.resolve_operand(left_node) {
            Ok(v) => v,
            Err(e) => return EvalOutcome::err(e),
        };
        let Operand::Value {
            value: lv,
            unit: lu,
        } = left
        else {
            return EvalOutcome::ok(EvalStatus::Unknown);
        };
        let mut matched = false;
        for item in set_node {
            let rv = match self.resolve_operand(item) {
                Ok(Operand::Value { value, unit }) => (value, unit),
                Ok(Operand::Missing) => return EvalOutcome::err("'in' set item cannot be missing"),
                Err(e) => return EvalOutcome::err(e),
            };
            if lv.type_name() != rv.0.type_name() || lu != rv.1 {
                return EvalOutcome::err("type or unit mismatch inside 'in' set");
            }
            if lv == rv.0 {
                matched = true;
            }
        }
        EvalOutcome::ok(if matched {
            EvalStatus::Pass
        } else {
            EvalStatus::Fail
        })
    }
}

fn parse_safe_int(v: &Value) -> Result<i64, String> {
    const MAX_SAFE_INT: u64 = (1_u64 << 53) - 1;
    let raw = v
        .as_number()
        .ok_or_else(|| "expected JSON integer".to_owned())?
        .to_string();
    if raw.contains('.') || raw.contains('e') || raw.contains('E') {
        return Err(format!("float number rejected for integer field: {raw}"));
    }
    let parsed: i64 = raw
        .parse()
        .map_err(|_| format!("integer out of i64 range: {raw}"))?;
    if parsed.unsigned_abs() > MAX_SAFE_INT {
        return Err(format!("integer outside JS safe range: {parsed}"));
    }
    Ok(parsed)
}

fn parse_typed_value(raw: &Value, field_type: &str) -> Result<TypedValue, String> {
    match field_type {
        "decimal" => {
            // AST-07: 显式拒绝 JSON 浮点数/数字，要求十进制字符串。
            let s = raw.as_str().ok_or_else(|| {
                "decimal field must be a string (JSON numbers rejected)".to_owned()
            })?;
            let dec = ExactDecimal::from_str(s).map_err(|e| e.to_string())?;
            Ok(TypedValue::Decimal(dec))
        }
        "int" => Ok(TypedValue::Int(parse_safe_int(raw)?)),
        "timestamp_ms" => Ok(TypedValue::TimestampMs(parse_safe_int(raw)?)),
        "string" => raw
            .as_str()
            .map(|s| TypedValue::String(s.to_owned()))
            .ok_or_else(|| "string field must be a string".to_owned()),
        "bool" => raw
            .as_bool()
            .map(TypedValue::Bool)
            .ok_or_else(|| "bool field must be a boolean".to_owned()),
        other => Err(format!("unsupported field type '{other}'")),
    }
}

/// 按默认或自定义预算求值五态类型化规则 AST。
#[must_use]
pub fn evaluate_predicate(
    predicate: &Value,
    fields: &BTreeMap<String, FieldSpec>,
    row: &serde_json::Map<String, Value>,
    budget: EvalBudget,
) -> EvalOutcome {
    let mut ctx = EvalCtx {
        fields,
        row,
        budget,
        ops: 0,
    };
    ctx.eval(predicate, 0)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::{json, Map, Value};

    use super::{evaluate_predicate, EvalBudget, EvalStatus, FieldSpec};

    fn int_fields() -> BTreeMap<String, FieldSpec> {
        let mut fields = BTreeMap::new();
        fields.insert(
            "n".to_owned(),
            FieldSpec {
                field_type: "int".to_owned(),
                unit: Some("count".to_owned()),
            },
        );
        fields
    }

    fn ts_fields() -> BTreeMap<String, FieldSpec> {
        let mut fields = BTreeMap::new();
        fields.insert(
            "ts".to_owned(),
            FieldSpec {
                field_type: "timestamp_ms".to_owned(),
                unit: Some("ms".to_owned()),
            },
        );
        fields
    }

    #[test]
    fn i64_min_in_row_int_does_not_panic_and_returns_error() {
        let predicate = json!({
            "op": "gte",
            "left": { "ref": "n" },
            "right": { "int": 0 }
        });
        let mut row = Map::new();
        row.insert("n".to_owned(), json!(i64::MIN));

        let outcome = evaluate_predicate(&predicate, &int_fields(), &row, EvalBudget::default());
        assert_eq!(outcome.status, EvalStatus::Error);
        assert!(outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("JS safe range")));
    }

    #[test]
    fn i64_min_in_row_timestamp_ms_does_not_panic_and_returns_error() {
        let predicate = json!({
            "op": "eq",
            "left": { "ref": "ts" },
            "right": { "ref": "ts" }
        });
        let mut row = Map::new();
        row.insert("ts".to_owned(), json!(i64::MIN));

        let outcome = evaluate_predicate(&predicate, &ts_fields(), &row, EvalBudget::default());
        assert_eq!(outcome.status, EvalStatus::Error);
        assert!(outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("JS safe range")));
    }

    #[test]
    fn i64_min_in_ast_int_literal_does_not_panic_and_returns_error() {
        let predicate = json!({
            "op": "eq",
            "left": { "ref": "n" },
            "right": { "int": i64::MIN }
        });
        let mut row = Map::new();
        row.insert("n".to_owned(), json!(0));

        let outcome = evaluate_predicate(&predicate, &int_fields(), &row, EvalBudget::default());
        assert_eq!(outcome.status, EvalStatus::Error);
        assert!(outcome
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("JS safe range")));
    }

    #[test]
    fn js_safe_int_bounds_accept_extremes_and_reject_overflow() {
        const MAX_SAFE: i64 = (1_i64 << 53) - 1;
        let predicate = json!({
            "op": "lte",
            "left": { "ref": "n" },
            "right": { "int": MAX_SAFE }
        });

        for valid in [-MAX_SAFE, -1, 0, MAX_SAFE] {
            let mut row = Map::new();
            row.insert("n".to_owned(), Value::from(valid));
            let outcome =
                evaluate_predicate(&predicate, &int_fields(), &row, EvalBudget::default());
            assert_eq!(outcome.status, EvalStatus::Pass, "valid={valid}");
        }

        for invalid in [i64::MIN, -MAX_SAFE - 1, MAX_SAFE + 1, i64::MAX] {
            let mut row = Map::new();
            row.insert("n".to_owned(), Value::from(invalid));
            let outcome =
                evaluate_predicate(&predicate, &int_fields(), &row, EvalBudget::default());
            assert_eq!(outcome.status, EvalStatus::Error, "invalid={invalid}");
        }
    }
}
