//! What an engine event does to the [`Watch`] state between two list
//! refreshes: rates and shares as progress arrives, the newest view on a
//! state change, and a job leaving when its last event carries no view.

use bw_core::api::events::{JobStateEvent, ProgressEvent};
use bw_core::api::job::JobView;
use bw_rpc_client::Event;

use super::Watch;

impl Watch {
    /// Patch what an event says about rates, sizes, and views. Membership
    /// changes — added, removed, a resync — are left to the next list.
    pub fn apply(&mut self, event: &Event) {
        match event {
            Event::JobProgress(progress) => self.hear_progress(progress),
            Event::JobState(state) => self.hear_state(state),
            Event::JobUpdated(updated) => self.put_view(&updated.job),
            // A new or gone job, and a resync, are picked up by the next list.
            Event::JobAdded(_) | Event::JobRemoved(_) | Event::Resync(_) => {}
        }
    }

    fn hear_progress(&mut self, progress: &ProgressEvent) {
        for reported in &progress.jobs {
            self.rates.insert(reported.id.clone(), reported.bytes_per_second);
            if let Some(job) = self.jobs.iter_mut().find(|job| job.id == reported.id) {
                job.completed_bytes = reported.completed_bytes;
                if reported.total_bytes.is_some() {
                    job.total_bytes = reported.total_bytes;
                }
            }
        }
    }

    fn hear_state(&mut self, state: &JobStateEvent) {
        match &state.job {
            Some(job) => self.put_view(job),
            // A state event with no view is the job's last word: it is gone.
            None => self.jobs.retain(|job| job.id != state.id),
        }
    }

    fn put_view(&mut self, job: &JobView) {
        match self.jobs.iter_mut().find(|each| each.id == job.id) {
            Some(slot) => *slot = job.clone(),
            None => self.jobs.push(job.clone()),
        }
    }
}
