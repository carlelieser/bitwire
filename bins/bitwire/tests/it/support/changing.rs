//! Five jobs the commands that change downloads are run on. The first two
//! share 25 characters of their ids, so each prints in full; the others
//! tell themselves apart by their first characters, so each prints at 8.

use bw_core::api::job::JobView;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};

use super::library::{job, sized};

pub const QUEUED: &str = "01HF8Q2K3M0000000000000001";
pub const PAUSED: &str = "01HF8Q2K3M0000000000000002";
pub const FAILED: &str = "01HG0A1B2C0000000000000003";
pub const COMPLETE: &str = "01J2K3M4N50000000000000004";
pub const ACTIVE: &str = "01J3000000000000000000000E";

pub fn jobs() -> Vec<JobView> {
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    [
        (QUEUED, "one.iso", State::Queued),
        (PAUSED, "two.iso", paused),
        (FAILED, "three.iso", failed),
        (COMPLETE, "four.iso", State::Complete),
        (ACTIVE, "five.iso", State::Active),
    ]
    .map(|(id, name, state)| sized(job(id, name, state), 0, Some(10)))
    .to_vec()
}
