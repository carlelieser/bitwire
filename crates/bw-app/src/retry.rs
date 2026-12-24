//! How long to wait before trying a source again (FEATURES F-2.3, NFR-R3).

use std::time::Duration;

use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, ClockPort, NetEnvPort, RandomPort, Retry};
use bw_core::time::Timestamp;

use crate::Settings;

/// Never retry one source sooner than this (NFR-R3).
const MIN_RETRY_GAP: Duration = Duration::from_millis(250);

/// `retry.max_attempts`, `retry.base`, `retry.cap`, and `retry.max_after`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Backoff {
    max_attempts: u32,
    base: Duration,
    cap: Duration,
    max_after: Duration,
}

impl From<&Settings> for Backoff {
    fn from(settings: &Settings) -> Self {
        Self {
            max_attempts: settings.max_attempts,
            base: settings.retry_base,
            cap: settings.retry_cap,
            max_after: settings.retry_max_after,
        }
    }
}

impl Backoff {
    /// A server's `Retry-After`, cut to `retry.max_after`: past the limit the
    /// job tries again anyway, and the server may ask again.
    pub fn limit_after(&self, after: Duration) -> Duration {
        after.min(self.max_after)
    }

    /// How long a `Retry-After` keeps a job from sending a new request: as
    /// long as the limit honors it, and never less than the retry gap.
    pub fn quiet_after(&self, after: Duration) -> Duration {
        self.limit_after(after).max(MIN_RETRY_GAP)
    }

    /// Full-jitter exponential backoff before try `attempts + 1`, its
    /// jitter drawn from `random`, or `None` once the failure should stand.
    /// With one source, `ChangeSource` has nowhere to go.
    pub fn delay(
        &self,
        failure: &AdapterFailure,
        attempts: u32,
        random: &dyn RandomPort,
    ) -> Option<Duration> {
        if attempts > self.max_attempts {
            return None;
        }
        let delay = match failure.retry {
            Retry::Fatal | Retry::ChangeSource => return None,
            Retry::TransientAfter(delay) => self.limit_after(delay),
            Retry::Transient => {
                let doubling = 2_u32.saturating_pow(attempts.saturating_sub(1));
                let ceiling = self.base.saturating_mul(doubling).min(self.cap);
                ceiling.mul_f64(random.fraction())
            }
        };
        Some(delay.max(MIN_RETRY_GAP))
    }
}

/// The wall time `delay` from now, in whole seconds rounded up so it is never
/// before the real moment.
pub(crate) fn wall_after(clock: &dyn ClockPort, delay: Duration) -> Timestamp {
    let whole = i64::try_from(delay.as_secs()).unwrap_or(i64::MAX);
    let seconds = whole.saturating_add(i64::from(delay.subsec_nanos() > 0));
    Timestamp(clock.wall().0.saturating_add(seconds))
}

/// Whether `failure` is a network failure of a machine with no network,
/// which uses none of the job's retries.
pub(crate) fn is_offline(net_env: &dyn NetEnvPort, failure: &AdapterFailure) -> bool {
    failure.kind == JobErrorKind::Network && !net_env.is_online()
}
