//! What a speed limit may be (F-2.4): a rate per second from 1 KB/s to
//! 100 GB/s, and at most a few presets. A refusal names the value it is
//! about and the rule it broke, so a client can word it.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::bandwidth::RATES;

/// The most presets `limits.presets` keeps.
pub const MAX_PRESETS: usize = 8;

/// The value a refused limit was given as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum LimitField {
    /// `engine.setLimits`'s `download`.
    #[serde(rename = "download")]
    Download,
    /// A queue's `downloadLimit` in `queue.create` or `queue.update`, or a
    /// job's in `job.add` or `job.update`.
    #[serde(rename = "downloadLimit")]
    DownloadLimit,
    #[serde(rename = "limits.download")]
    LimitsDownload,
    #[serde(rename = "limits.presets")]
    LimitsPresets,
}

/// The rule a refused limit broke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "name", rename_all = "camelCase")]
pub enum LimitRule {
    /// Outside `min` to `max` bytes per second.
    OutOfRange { min: u64, max: u64 },
    /// More presets than `max`.
    TooManyPresets { max: u64 },
    /// Not a size per second such as `"5MB"`.
    NotARate,
}

impl LimitRule {
    pub fn out_of_range() -> Self {
        Self::OutOfRange {
            min: *RATES.start(),
            max: *RATES.end(),
        }
    }

    pub fn too_many_presets() -> Self {
        Self::TooManyPresets {
            max: MAX_PRESETS as u64,
        }
    }
}

impl fmt::Display for LimitRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange { .. } => {
                formatter.write_str("a speed limit must be from 1KB to 100GB per second")
            }
            Self::TooManyPresets { max } => {
                write!(formatter, "there can be at most {max} speed limit presets")
            }
            Self::NotARate => formatter.write_str("a speed limit is a size per second such as 5MB or 500KB"),
        }
    }
}

/// A refused limit: which value, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitRefusal {
    pub field: LimitField,
    pub rule: LimitRule,
}

impl fmt::Display for LimitRefusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.rule.fmt(formatter)
    }
}

impl std::error::Error for LimitRefusal {}

/// `rate` in bytes per second if it is within [`RATES`].
pub fn checked_rate(rate: u64, field: LimitField) -> Result<u64, LimitRefusal> {
    if RATES.contains(&rate) {
        return Ok(rate);
    }
    Err(LimitRefusal {
        field,
        rule: LimitRule::out_of_range(),
    })
}

/// Refuses a `limit` that is not unlimited and not within [`RATES`].
pub fn check_limit(limit: Option<u64>, field: LimitField) -> Result<(), LimitRefusal> {
    limit.map_or(Ok(()), |rate| checked_rate(rate, field).map(|_| ()))
}
