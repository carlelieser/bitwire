//! Seeding is not a job state, so a `Complete` job carries where it is.

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// In thousandths, so ratios compare exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ratio(u32);

impl Ratio {
    pub const DEFAULT_LIMIT: Self = Self(1000);
    pub const MAX: Self = Self(100_000);

    pub fn from_thousandths(thousandths: u32) -> Self {
        Self(thousandths.min(Self::MAX.0))
    }

    pub fn thousandths(self) -> u32 {
        self.0
    }

    pub fn of(uploaded: u64, base: u64) -> Option<Self> {
        if base == 0 {
            return None;
        }
        let thousandths = u128::from(uploaded) * 1000 / u128::from(base);
        Some(Self(u32::try_from(thousandths).unwrap_or(u32::MAX)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedLimits {
    pub ratio: Option<Ratio>,
    pub time: Option<Duration>,
}

impl Default for SeedLimits {
    fn default() -> Self {
        Self {
            ratio: Some(Ratio::DEFAULT_LIMIT),
            time: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeedProgress {
    pub uploaded: u64,
    pub downloaded: u64,
    pub selected: u64,
    pub seeding_for: Duration,
}

impl SeedProgress {
    /// Over the selected size when nothing was downloaded, as when the files were already on disk.
    pub fn ratio(&self) -> Option<Ratio> {
        let base = if self.downloaded > 0 {
            self.downloaded
        } else {
            self.selected
        };
        Ratio::of(self.uploaded, base)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeedStop {
    Ratio,
    Time,
    User,
}

impl SeedLimits {
    pub fn reached(&self, progress: &SeedProgress) -> Option<SeedStop> {
        let is_ratio_reached = self
            .ratio
            .zip(progress.ratio())
            .is_some_and(|(limit, ratio)| ratio >= limit);
        let is_time_reached = self.time.is_some_and(|limit| progress.seeding_for >= limit);
        if is_ratio_reached {
            Some(SeedStop::Ratio)
        } else if is_time_reached {
            Some(SeedStop::Time)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Seeding {
    Active,
    Metered,
    Stopped { reason: SeedStop },
}

impl Seeding {
    pub fn is_seeding(self) -> bool {
        !matches!(self, Self::Stopped { .. })
    }
}
