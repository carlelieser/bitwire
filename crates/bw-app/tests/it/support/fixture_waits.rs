//! The fixture's waits: each ends on a change the engine's fakes report.

use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::ports::JobRecord;

use super::{Fixture, Watch};

impl Fixture {
    /// Every change the engine's fakes report: commits, events, streams,
    /// and the engine's timers.
    pub fn watch(&self) -> Watch {
        Watch::new(vec![
            self.state.commits(),
            self.events.published(),
            self.protocol.changes(),
            self.woke.clone(),
        ])
    }

    /// Waits until the job satisfies `condition`.
    pub async fn wait_for(&self, id: JobId, condition: impl Fn(&JobRecord) -> bool) -> JobRecord {
        let look = async || {
            let job = self.engine.job(id).await.expect("job exists");
            if condition(&job) {
                Ok(job)
            } else {
                Err(format!("{job:?}"))
            }
        };
        self.watch().until("the job get there", look).await
    }

    pub async fn wait_for_state(&self, id: JobId, state: State) -> JobRecord {
        self.wait_for(id, |job| job.state == state).await
    }

    /// Waits until `condition` holds.
    pub async fn until(&self, what: &str, condition: impl Fn() -> bool) {
        let look = async || {
            if condition() {
                Ok(())
            } else {
                Err("nothing".to_owned())
            }
        };
        self.watch().until(what, look).await;
    }
}
