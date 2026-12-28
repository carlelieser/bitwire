use std::ops::RangeInclusive;
use std::time::Duration;

use bw_core::api::settings::MAX_CONNECTIONS_PER_JOB;

pub(crate) const PER_JOB: RangeInclusive<u16> = 1..=MAX_CONNECTIONS_PER_JOB;
pub(super) const PER_HOST: RangeInclusive<u16> = 1..=64;
pub(super) const GLOBAL: RangeInclusive<u16> = 1..=256;
pub(super) const MIN_SEGMENT: RangeInclusive<u64> = 256 * 1024..=16 * 1024 * 1024;
pub(super) const READ_TIMEOUT: RangeInclusive<Duration> = Duration::from_secs(5)..=Duration::from_secs(600);
pub(super) const STALL_AFTER: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(600);
pub(super) const MAX_ATTEMPTS: RangeInclusive<u32> = 0..=50;
pub(super) const RETRY_BASE: RangeInclusive<Duration> =
    Duration::from_millis(100)..=Duration::from_secs(3_600);
pub(super) const RETRY_CAP: RangeInclusive<Duration> = Duration::from_secs(1)..=Duration::from_secs(86_400);
pub(super) const RETRY_MAX_AFTER: RangeInclusive<Duration> =
    Duration::from_secs(1)..=Duration::from_secs(86_400);
pub(super) const IDLE_EXIT: RangeInclusive<Duration> = Duration::from_secs(60)..=Duration::from_secs(86_400);
pub(super) const WELCOME_VERSION: RangeInclusive<u32> = 0..=u32::MAX;
pub(super) const CAPTURE_MIN_SIZE: RangeInclusive<u64> = 1..=10 * 1024 * 1024 * 1024;
