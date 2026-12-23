//! Seeding (FEATURES F-2.10, "Seeding"): a complete torrent job uploads
//! until its ratio or its time limit is reached. Seeding is not a job
//! state (ARCHITECTURE §5.1): a `Complete` job carries where it is.

use std::time::Duration;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A share ratio in thousandths, so `1.0` is 1000 and ratios compare
/// exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ratio(u32);

impl Ratio {
    /// The ratio a seeding job stops at unless the settings say otherwise.
    pub const DEFAULT_LIMIT: Self = Self(1000);
    /// The highest ratio limit: 100.
    pub const MAX: Self = Self(100_000);

    /// A ratio limit of `thousandths`, at most [`Ratio::MAX`].
    pub fn from_thousandths(thousandths: u32) -> Self {
        Self(thousandths.min(Self::MAX.0))
    }

    pub fn thousandths(self) -> u32 {
        self.0
    }

    /// `uploaded` over `base`, rounded down, at most `u32::MAX`
    /// thousandths; `None` with nothing to divide by.
    pub fn of(uploaded: u64, base: u64) -> Option<Self> {
        if base == 0 {
            return None;
        }
        let thousandths = u128::from(uploaded) * 1000 / u128::from(base);
        Some(Self(u32::try_from(thousandths).unwrap_or(u32::MAX)))
    }
}

/// When a seeding job stops; `None` for a limit means no limit.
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

/// What a seeding job has done so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SeedProgress {
    pub uploaded: u64,
    /// Bytes of payload downloaded over the job's life.
    pub downloaded: u64,
    /// The bytes of the selected files.
    pub selected: u64,
    /// Time spent seeding, not counting time held.
    pub seeding_for: Duration,
}

impl SeedProgress {
    /// Uploaded over downloaded; over the selected size for a job that
    /// downloaded nothing, as when its files were already on disk.
    pub fn ratio(&self) -> Option<Ratio> {
        let base = if self.downloaded > 0 {
            self.downloaded
        } else {
            self.selected
        };
        Ratio::of(self.uploaded, base)
    }
}

/// Why a job stopped seeding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeedStop {
    Ratio,
    Time,
    /// The person stopped it.
    User,
}

impl SeedLimits {
    /// The limit `progress` has reached, ratio first; `None` while seeding
    /// goes on.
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

/// Where a complete torrent job is with seeding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Seeding {
    /// Uploading to peers.
    Active,
    /// Waiting for a network that is not metered.
    Metered,
    /// Done; `reason` says why.
    Stopped { reason: SeedStop },
}

impl Seeding {
    /// Whether the job still seeds or will again on its own: it keeps the
    /// engine from going idle, and its upload bucket.
    pub fn is_seeding(self) -> bool {
        !matches!(self, Self::Stopped { .. })
    }
}
