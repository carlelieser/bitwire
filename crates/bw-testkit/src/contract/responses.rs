//! `StatePort` last responses: one reads back exactly, needs its job,
//! is replaced by a later one, is left alone by a job write, is deleted
//! alone, and leaves with its job.

use bw_core::ids::JobId;
use bw_core::ports::{JobRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::response::ProbeResponse;

use super::state::{MAIN, commit, job};

pub async fn run(state: &dyn StatePort) {
    let owner = job(50, MAIN, "seen.iso", "https://example.com/seen.iso");
    assert_eq!(read(state, owner.id).await, None, "an unknown job has none");
    let orphan = state.commit(vec![put(owner.id, 200)]).await;
    assert_eq!(
        orphan.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent),
        "a response needs its job"
    );

    commit(state, vec![StateWrite::put_job(owner.clone())]).await;
    assert_eq!(read(state, owner.id).await, None, "a job starts without one");
    commit(state, vec![put(owner.id, 200)]).await;
    assert_eq!(
        read(state, owner.id).await,
        Some(response(200)),
        "reads back exactly"
    );
    commit(state, vec![put(owner.id, 404)]).await;
    assert_eq!(
        read(state, owner.id).await,
        Some(response(404)),
        "a later one replaces it"
    );
    kept_by_job_writes(state, &owner).await;
    deleted_alone_and_with_job(state, owner.id).await;
}

async fn kept_by_job_writes(state: &dyn StatePort, owner: &JobRecord) {
    let moved = JobRecord {
        completed_bytes: 99,
        ..owner.clone()
    };
    commit(state, vec![StateWrite::put_job(moved)]).await;
    assert_eq!(
        read(state, owner.id).await,
        Some(response(404)),
        "a job write leaves it alone"
    );
}

async fn deleted_alone_and_with_job(state: &dyn StatePort, id: JobId) {
    commit(state, vec![StateWrite::DeleteLastResponse(id)]).await;
    assert_eq!(read(state, id).await, None, "a response is deleted alone");
    assert!(state.job(id).await.expect("read").is_some(), "its job stays");
    commit(state, vec![StateWrite::DeleteLastResponse(id)]).await;

    commit(state, vec![put(id, 200), StateWrite::DeleteJob(id)]).await;
    assert_eq!(read(state, id).await, None, "the response left with its job");
}

fn response(status: u16) -> ProbeResponse {
    ProbeResponse::capture(
        status,
        [("content-type", &b"text/plain"[..]), ("set-cookie", b"a=b")],
    )
}

fn put(job: JobId, status: u16) -> StateWrite {
    StateWrite::PutLastResponse {
        job,
        response: response(status),
    }
}

async fn read(state: &dyn StatePort, job: JobId) -> Option<ProbeResponse> {
    state.last_response(job).await.expect("read")
}
