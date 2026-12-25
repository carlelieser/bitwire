//! A read that fails: the view is read whole after a wait that doubles
//! from [`FLUSH`] up to [`LONGEST_WAIT`], cut by up to half of it at
//! random so views that fail together do not try again together; a run
//! of failures is logged once as it begins, by the error's kind alone
//! (#247), and once as it ends.

use std::time::Duration;

use super::flush::FLUSH;
use super::run::Actor;
use crate::AppError;

/// The longest wait before a view tries a failed read again.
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

    /// Ends a run of failures, if one was on.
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

/// The wait after `failures` failed reads in a row: [`FLUSH`], doubled for
/// each failure after the first, at most [`LONGEST_WAIT`], less up to
/// half of it by `fraction`, a draw in `[0, 1)`.
fn wait(failures: u32, fraction: f64) -> Duration {
    let doubling = 2_u32.saturating_pow(failures.saturating_sub(1));
    let longest = FLUSH.saturating_mul(doubling).min(LONGEST_WAIT);
    longest.mul_f64(1.0 - fraction / 2.0)
}
