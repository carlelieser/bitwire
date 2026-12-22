//! `StatePort` request contexts: a sealed context reads back exactly, needs
//! its job, outlives a rewrite of the job, leaves with it, and counts
//! towards whether any context is stored.

use bw_core::ids::JobId;
use bw_core::ports::{SealedContext, StateErrorKind, StatePort, StateWrite};

use super::state::{MAIN, commit, job};

pub async fn run(state: &dyn StatePort) {
    let owner = job(40, MAIN, "private.iso", "https://example.com/private.iso");
    assert_eq!(read(state, owner.id).await, None, "an unknown job has no context");
    assert!(!has_any(state).await, "no context is stored yet");
    let orphan = state.commit(vec![put(owner.id, 1)]).await;
    assert_eq!(
        orphan.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent),
        "a context needs its job"
    );

    commit(state, vec![StateWrite::put_job(owner.clone()), put(owner.id, 1)]).await;
    assert_eq!(read(state, owner.id).await, Some(sealed(1)), "reads back exactly");
    assert!(has_any(state).await, "a stored context counts");
    commit(state, vec![put(owner.id, 2)]).await;
    assert_eq!(
        read(state, owner.id).await,
        Some(sealed(2)),
        "a later one replaces it"
    );
    let moved = bw_core::ports::JobRecord {
        completed_bytes: 99,
        ..owner.clone()
    };
    commit(state, vec![StateWrite::put_job(moved)]).await;
    assert_eq!(
        read(state, owner.id).await,
        Some(sealed(2)),
        "a job write leaves the context alone"
    );

    commit(state, vec![StateWrite::DeleteRequestContext(owner.id)]).await;
    assert_eq!(read(state, owner.id).await, None, "a context is deleted alone");
    assert!(
        state.job(owner.id).await.expect("read").is_some(),
        "its job stays"
    );
    commit(state, vec![StateWrite::DeleteRequestContext(owner.id)]).await;

    commit(state, vec![put(owner.id, 3), StateWrite::DeleteJob(owner.id)]).await;
    assert_eq!(read(state, owner.id).await, None, "the context left with its job");
    assert!(!has_any(state).await, "none is left");
}

async fn has_any(state: &dyn StatePort) -> bool {
    state.has_request_contexts().await.expect("read")
}

fn sealed(seed: u8) -> SealedContext {
    SealedContext {
        nonce: vec![seed; 24],
        ciphertext: vec![seed, 0, 0xff, seed],
    }
}

fn put(job: JobId, seed: u8) -> StateWrite {
    StateWrite::PutRequestContext {
        job,
        sealed: sealed(seed),
    }
}

async fn read(state: &dyn StatePort, job: JobId) -> Option<SealedContext> {
    state.request_context(job).await.expect("read")
}
