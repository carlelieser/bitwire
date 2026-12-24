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
    // The change carries what the wording needs; the job may be gone by now.
    let alert = match change.current {
        JobState::Complete => (Kind::Finished, wording::finished(&change.id, &change.name)),
        JobState::Failed => (
            Kind::Failed,
            wording::failed(&change.id, &change.name, change.error.as_ref()),
        ),
        _ => return None,
    };
    (!is_attended()).then_some(alert)
}
