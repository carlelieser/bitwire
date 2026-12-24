//! Which engine events notify (FEATURES §5 "Job list"): a job that finishes
//! or fails while nobody is looking at the main window.

use bw_core::api::Request;
use bw_core::api::events::JobStateEvent;
use bw_core::api::job::JobState;

use super::content::{Content, Kind};
use super::wording;

/// The notification for `event`, if it calls for one; none while the person
/// looks at the main window. `is_attended` waits on the main thread, so it
/// is asked only once a job did finish or fail.
pub fn job_alert(event: &Request, is_attended: impl FnOnce() -> bool) -> Option<(Kind, Content)> {
    if event.method != "job.state" {
        return None;
    }
    let change: JobStateEvent = serde_json::from_value(event.params.clone()).ok()?;
    if change.current == change.previous {
        return None;
    }
    // The wording needs the job; one that is gone by now has no one to tell.
    let job = change.view.as_ref()?;
    let alert = match change.current {
        JobState::Complete => (Kind::Finished, wording::finished(job)),
        JobState::Failed => (Kind::Failed, wording::failed(job)),
        _ => return None,
    };
    (!is_attended()).then_some(alert)
}
