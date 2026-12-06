//! 任意精度十进制精确解析与比较（零 IEEE-754 浮点近似）。

use std::cmp::Ordering;
use std::str::FromStr;

use crate::OdeError;

/// 规范化后的任意精度十进制数。
///
/// 内部以符号、去前导零整数位与去尾随零小数位表示，零统一为非负空位，
/// 支持远超 `f64` 与 `i128` 精度的金融价格与数量精确比较。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExactDecimal {
    negative: bool,
    int_digits: String,
    frac_digits: String,
}

impl ExactDecimal {
    /// 判断是否为零。
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.int_digits.is_empty() && self.frac_digits.is_empty()
    }

    /// 判断是否为严格负数（`< 0`）。
    #[must_use]
    pub fn is_negative(&self) -> bool {
        self.negative && !self.is_zero()
    }
}

impl FromStr for ExactDecimal {
    type Err = OdeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed != input {
            return Err(OdeError::InvalidDecimal(input.to_owned()));
        }
        let (negative, rest) = if let Some(s) = trimmed.strip_prefix('-') {
            (true, s)
        } else if let Some(s) = trimmed.strip_prefix('+') {
            (false, s)
        } else {
            (false, trimmed)
        };
        if rest.is_empty() {
            return Err(OdeError::InvalidDecimal(input.to_owned()));
        }
        let mut parts = rest.split('.');
        let int_raw = parts
            .next()
            .ok_or_else(|| OdeError::InvalidDecimal(input.to_owned()))?;
        let frac_raw = parts.next();
        if parts.next().is_some() {
            return Err(OdeError::InvalidDecimal(input.to_owned()));
        }
        if int_raw.is_empty() || !int_raw.bytes().all(|b| b.is_ascii_digit()) {
            return Err(OdeError::InvalidDecimal(input.to_owned()));
        }
        let frac_part = match frac_raw {
            Some(f) => {
                if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(OdeError::InvalidDecimal(input.to_owned()));
                }
                f
            }
            None => "",
        };
        let int_digits = int_raw.trim_start_matches('0').to_owned();
        let frac_digits = frac_part.trim_end_matches('0').to_owned();
        let is_zero = int_digits.is_empty() && frac_digits.is_empty();
        Ok(Self {
            negative: negative && !is_zero,
            int_digits,
            frac_digits,
        })
    }
}

impl Ord for ExactDecimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.is_zero() && other.is_zero() {
            return Ordering::Equal;
        }
        match (self.negative, other.negative) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => cmp_magnitude(self, other),
            (true, true) => cmp_magnitude(other, self),
        }
    }
}

impl PartialOrd for ExactDecimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn cmp_magnitude(a: &ExactDecimal, b: &ExactDecimal) -> Ordering {
    match a.int_digits.len().cmp(&b.int_digits.len()) {
        Ordering::Equal => match a.int_digits.cmp(&b.int_digits) {
            Ordering::Equal => a.frac_digits.cmp(&b.frac_digits),
            ord => ord,
        },
        ord => ord,
    }
}
