//! 语义锁钉住与摘要校验（无热路径全图查询）。

use serde::{Deserialize, Serialize};

use crate::OdeError;

/// 下游运行仓消费的受管域语义锁钉住坐标。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticLockPin {
    /// 域标识（如 `crypto_market_data`）。
    pub domain: String,
    /// 精确语义版本（禁止 `latest`）。
    pub version: String,
    /// `semantic.lock.json` 的 `sha256:<64 hex>` 摘要。
    pub lock_digest: String,
    /// 域规范语义摘要 `sha256:<64 hex>`。
    pub canonical_semantic_digest: String,
}

impl SemanticLockPin {
    /// 校验锁格式合法性（精确 `SemVer` 与 `sha256:` 64 位十六进制摘要）。
    ///
    /// # Errors
    ///
    /// 当 `domain` 为空、`version` 不是精确三段式 `SemVer`，或任一摘要不符合
    /// `sha256:<64 hex>` 格式时返回 [`OdeError::LockMismatch`]。
    pub fn validate_format(&self) -> Result<(), OdeError> {
        if self.domain.trim().is_empty() {
            return Err(OdeError::LockMismatch(
                "domain must not be empty".to_owned(),
            ));
        }
        if self.version == "latest" || self.version.split('.').count() != 3 {
            return Err(OdeError::LockMismatch(format!(
                "version must be pinned SemVer, got '{}'",
                self.version
            )));
        }
        if !is_sha256_prefixed(&self.lock_digest) {
            return Err(OdeError::LockMismatch(format!(
                "invalid lock_digest: '{}'",
                self.lock_digest
            )));
        }
        if !is_sha256_prefixed(&self.canonical_semantic_digest) {
            return Err(OdeError::LockMismatch(format!(
                "invalid canonical_semantic_digest: '{}'",
                self.canonical_semantic_digest
            )));
        }
        Ok(())
    }

    /// 核对运行期观察到的语义锁摘要是否与钉住锁一致。
    ///
    /// # Errors
    ///
    /// 当锁格式校验失败或 `observed_lock_digest` 与 `lock_digest` 不一致时返回
    /// [`OdeError::LockMismatch`]。
    pub fn verify_lock_digest(&self, observed_lock_digest: &str) -> Result<(), OdeError> {
        self.validate_format()?;
        if self.lock_digest != observed_lock_digest {
            return Err(OdeError::LockMismatch(format!(
                "domain {}@{} expected {}, got {}",
                self.domain, self.version, self.lock_digest, observed_lock_digest
            )));
        }
        Ok(())
    }
}

/// 判定字符串是否为小写 `sha256:<64 hex>` 格式。
#[must_use]
pub fn is_sha256_prefixed(value: &str) -> bool {
    let Some(hex) = value.strip_prefix("sha256:") else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
