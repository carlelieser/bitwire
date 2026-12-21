//! Which engine events notify (FEATURES §5 "Job list"): a job that finishes
//! or fails while nobody is looking at the main window.

use bw_core::api::Request;
use bw_core::api::events::JobStateEvent;
use bw_core::api::job::JobState;

use super::content::{Content, Kind};
use super::wording;

/// The notification for `event`, if it calls for one; none while the person
/// looks at the main window.
pub fn job_alert(event: &Request, is_attended: bool) -> Option<(Kind, Content)> {
    if event.method != "job.state" || is_attended {
        return None;
    }
    let change: JobStateEvent = serde_json::from_value(event.params.clone()).ok()?;
    if change.job.state == change.previous {
        return None;
    }
    match change.job.state {
        JobState::Complete => Some((Kind::Finished, wording::finished(&change.job))),
        JobState::Failed => Some((Kind::Failed, wording::failed(&change.job))),
        _ => None,
    }
}
