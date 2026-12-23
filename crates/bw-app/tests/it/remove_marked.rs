//! A job a batch marks and then gives back goes on exactly as it was
//! (ARCHITECTURE §9.2): its task waits out the mark instead of ending, and
//! a pause of every job that met the mark lands as the batch lets go.

use std::time::Duration;

use crate::remove_races::{add_to, gated};
use crate::support::{GatedProtocol, URL, idle};
use bw_app::{Data, Group, Removal, Skip};
use bw_core::job::{JobErrorKind, PauseReason, State};
use bw_core::ports::{AdapterFailure, Retry};

const FINISHED_ONLY: Removal = Removal {
    data: Data::Keep,
    expect: Some(Group::Finished),
};

#[tokio::test(start_paused = true)]
async fn a_waiting_job_a_batch_gives_back_goes_on_with_its_retry() {
    let protocol = GatedProtocol::open();
    let busy = AdapterFailure::new(JobErrorKind::HttpStatus, Retry::Transient, "HTTP 503");
    protocol.fail_next_open(busy);
    let (fixture, port) = gated(protocol).await;
    let id = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.wait_for_state(id, State::Waiting).await;
    let engine = fixture.engine.clone();

    // The retry falls due while the batch holds the job marked.
    port.hold_next_read_of(id);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], FINISHED_ONLY).await });
    port.read_held().await;
    tokio::time::advance(Duration::from_secs(61)).await;
    idle().await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    let reasons: Vec<Skip> = removed.jobs.skipped.iter().map(|skip| skip.reason).collect();
    assert_eq!(reasons, [Skip::StateChanged], "the unfinished job stays");
    fixture.wait_for_state(id, State::Complete).await;
}

#[tokio::test(start_paused = true)]
async fn a_pause_of_every_job_counts_a_marked_one_and_pauses_it_once_given_back() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let id = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    let engine = fixture.engine.clone();

    port.hold_next_read_of(id);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], FINISHED_ONLY).await });
    port.read_held().await;
    let paused = fixture.engine.pause_all().await.expect("pause all");
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert!(paused.done.is_empty(), "{:?}", paused.done);
    let reasons: Vec<Skip> = paused.skipped.iter().map(|skip| skip.reason).collect();
    assert_eq!(
        reasons,
        [Skip::NotAllowed],
        "the marked job is counted as skipped"
    );
    assert_eq!(removed.jobs.skipped.len(), 1, "the batch gave the job back");
    let all = State::Paused {
        reason: PauseReason::All,
        resume_step: None,
    };
    fixture.wait_for_state(id, all).await;
}
