//! How long to wait before trying a source again (FEATURES F-2.3, NFR-R3).

use std::time::Duration;

use bw_core::ports::{AdapterFailure, Retry};

use crate::Settings;

/// Never retry one source sooner than this (NFR-R3).
const MIN_RETRY_GAP: Duration = Duration::from_millis(250);

/// `retry.max_attempts`, `retry.base`, and `retry.cap`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Backoff {
    max_attempts: u32,
    base: Duration,
    cap: Duration,
}

impl From<&Settings> for Backoff {
    fn from(settings: &Settings) -> Self {
        Self {
            max_attempts: settings.max_attempts,
            base: settings.retry_base,
            cap: settings.retry_cap,
        }
    }
}

impl Backoff {
    /// Full-jitter exponential backoff before try `attempts + 1`, or `None`
    /// once the failure should stand. With one source, `ChangeSource` has
    /// nowhere to go.
    pub fn delay(&self, failure: &AdapterFailure, attempts: u32) -> Option<Duration> {
        if attempts > self.max_attempts {
            return None;
        }
        let delay = match failure.retry {
            Retry::Fatal | Retry::ChangeSource => return None,
            Retry::TransientAfter(delay) => delay,
            Retry::Transient => {
                let doubling = 2_u32.saturating_pow(attempts.saturating_sub(1));
                let ceiling = self.base.saturating_mul(doubling).min(self.cap);
                ceiling.mul_f64(fastrand::f64())
            }
        };
        Some(delay.max(MIN_RETRY_GAP))
    }
}
