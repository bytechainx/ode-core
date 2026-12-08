//! ODE v2.0 canonical Rust semantic core (`OD-5`).
//!
//! 本 crate 是 ODE v2.0 生产级确定性语义求值与运行边界核心，提供：
//! - `canonical`: `ode-canonical-json-v1` 确定性 JSON 规范化与 SHA-256 摘要（按 Unicode 码点序排序，与元仓参考层逐字节等价）；
//! - `decimal`: 任意精度十进制精确解析与比较（拒绝 IEEE-754 浮点近似）；
//! - `ast`: 五态类型化规则 AST 求值器（Kleene 三值逻辑、单位严格相等、操作符白名单、深度与操作预算）；
//! - `lock`: 语义锁钉住与摘要校验（无热路径全图查询）；
//! - `kline`: Binance Spot Kline 试点 C-04 七字段身份、四态 `Finality` 与 6 条 OHLC/Volume 运行边界不变量。

pub mod ast;
pub mod canonical;
pub mod decimal;
pub mod kline;
pub mod lock;

use thiserror::Error;

/// ODE canonical core 统一错误类型。
#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum OdeError {
    /// 非法十进制字面量（或试图传入 JSON 浮点数）。
    #[error("invalid decimal literal: {0}")]
    InvalidDecimal(String),
    /// 规范化 JSON 序列化失败。
    #[error("canonical json serialization error: {0}")]
    Canonicalization(String),
    /// 语义锁格式或摘要不匹配。
    #[error("semantic lock mismatch: {0}")]
    LockMismatch(String),
    /// C-04 七字段系列键校验失败。
    #[error("invalid C-04 series key: {0}")]
    InvalidSeriesKey(String),
}
