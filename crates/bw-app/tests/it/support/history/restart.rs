//! A [`History`]'s engine started again on the same store.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bw_core::retention::Retention;

use super::super::Setup;
use super::{Begin, History};

impl History {
    /// Stops the engine, and starts another on the same store once the
    /// machine was off for `off`, its wall clock `skew` seconds off as it
    /// starts. Ids the next seeds take go on from this history's.
    pub async fn restart(self, off: Duration, skew: i64) -> Self {
        self.fixture.engine.stop().await;
        self.start_again(off, skew).await
    }

    /// As [`Self::restart`], with no stop: the engine ends as a crash
    /// ends it, keeping only what it stored before.
    pub async fn restart_after_crash(self, off: Duration, skew: i64) -> Self {
        self.start_again(off, skew).await
    }

    /// As [`Self::restart_after_crash`], returning once the engine has
    /// started, its first pass due.
    pub async fn relaunch(self, off: Duration, skew: i64) -> Self {
        let next = self.next.load(Ordering::SeqCst);
        let unaged = self.unaged.clone();
        let begin = self.again(off, skew);
        drop(self);
        let mut restarted = Self::launch(begin).await;
        restarted.next.store(next, Ordering::SeqCst);
        restarted.unaged = unaged;
        restarted
    }

    async fn start_again(self, off: Duration, skew: i64) -> Self {
        let restarted = self.relaunch(off, skew).await;
        restarted.finished_pass(Duration::ZERO).await;
        restarted
    }

    /// The policy the engine keeps now, which the next start keeps too.
    fn policy_in_effect(&self) -> Retention {
        let text = self.fixture.engine.settings().history.retention;
        text.parse().expect("a policy")
    }

    fn again(&self, off: Duration, skew: i64) -> Begin {
        let setup = Setup {
            state: Arc::clone(&self.fixture.state),
            storage: Arc::clone(&self.fixture.storage),
            ..Setup::default()
        };
        Begin {
            setup,
            batch: self.batch,
            mark: self.mark,
            started: self.now() + i64::try_from(off.as_secs()).expect("seconds"),
            skew,
            seen: None,
            ..Begin::new(self.policy_in_effect())
        }
    }
}
