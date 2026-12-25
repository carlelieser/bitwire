//! The random cut keeps views that fail together from trying again
//! together. A run of failures is logged by the error's kind alone, once as
//! it begins and once as it ends.

use std::time::Duration;

use super::flush::FLUSH;
use super::run::Actor;
use crate::AppError;

const LONGEST_WAIT: Duration = Duration::from_secs(30);

impl Actor {
    pub(super) fn failed(&mut self, error: &AppError) {
        self.failures = self.failures.saturating_add(1);
        if self.failures == 1 {
            self.warn(format!(
                "a list view could not read the store, and reads it again until it can ({})",
                error.logged()
            ));
        }
        self.is_lagged = true;
        let wait = wait(self.failures, self.ports.random.fraction());
        let at = self.ports.clock.now() + wait;
        self.flush_at.get_or_insert(at);
    }

    pub(super) fn recovered(&mut self) {
        if self.failures == 0 {
            return;
        }
        let failures = std::mem::take(&mut self.failures);
        self.warn(format!(
            "a list view read the store again after {failures} failed reads"
        ));
    }

    fn warn(&self, line: String) {
        drop(self.ports.warnings.send(line));
    }
}

fn wait(failures: u32, fraction: f64) -> Duration {
    let doubling = 2_u32.saturating_pow(failures.saturating_sub(1));
    let longest = FLUSH.saturating_mul(doubling).min(LONGEST_WAIT);
    longest.mul_f64(1.0 - fraction / 2.0)
}
