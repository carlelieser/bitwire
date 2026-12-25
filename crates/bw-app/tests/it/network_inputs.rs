//! A saved job whose link names a file on another machine, as a row
//! stored before #464 can, fails as the engine starts and again when
//! retried, so nothing opens it (#511).

use std::path::PathBuf;

use crate::support::owed::start_again;
use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::AddJob;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, JobRecord, StatePort, StateWrite};

const SHARED: &str = "//server/share/a.torrent";

const FAILED: State = State::Failed(Failure {
    kind: JobErrorKind::NoSource,
    failed_step: None,
});

/// What a job refused for its link says.
fn refused(job: &JobRecord) -> (State, Option<FailureDetail>, Option<String>) {
    let message = job.error_message.as_ref().map(ToString::to_string);
    (job.state, job.error_detail, message)
}

#[tokio::test(start_paused = true)]
async fn a_saved_link_to_a_file_on_another_machine_fails_its_job_at_start_and_at_retry() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    let saved = JobRecord {
        input: Locator::File(PathBuf::from(SHARED)),
        state: State::Paused {
            reason: PauseReason::User,
            resume_step: None,
        },
        ..fixture.wait_for_state(id, State::Complete).await
    };
    let writes = vec![StateWrite::put_job(saved)];
    fixture.state.commit(writes).await.expect("store the row");
    let expected = (
        FAILED,
        Some(FailureDetail::NetworkPath),
        Some(format!("{SHARED} isn't on one of this computer's own drives")),
    );

    let again = start_again(&fixture).await;

    let reloaded = again.engine.job(id).await.expect("the job");
    assert_eq!(refused(&reloaded), expected, "failed as the engine started");
    again.engine.retry(id, false).await.expect("retry");
    let retried = again.wait_for(id, |job| job.state.is_terminal()).await;
    assert_eq!(refused(&retried), expected, "failed again when retried");
}
