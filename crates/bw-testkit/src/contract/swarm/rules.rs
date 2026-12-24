//! What the port asks of a join and a leave: a job that does not fit its
//! torrent is refused, a flush that fails is reported, and allowing
//! discovery changes nothing about the peers a session was given.

use std::sync::Arc;

use bw_core::job::JobErrorKind;
use bw_core::ports::{ProtocolError, Retry, StoragePort, SwarmEvent, SwarmJob};
use bw_core::torrent::{FilePriority, InfoHashes, PieceSet};

use super::durable::Places;
use super::{Suite, next};

pub(super) async fn run(suite: &Suite<'_>) {
    a_job_that_does_not_fit_its_torrent_is_refused(suite).await;
    a_flush_that_fails_is_reported_by_leave(suite).await;
    allowing_discovery_keeps_the_peers_given(suite).await;
}

async fn a_job_that_does_not_fit_its_torrent_is_refused(suite: &Suite<'_>) {
    let trial = suite.trial(30);
    let parts = trial.parts(&[]).await;
    let fits = trial.job(&parts, None, PieceSet::empty(suite.piece_count()));
    let mut short = fits.clone();
    short.parts.pop();
    let mut long = fits.clone();
    long.priorities.push(FilePriority::Normal);
    let mut other = fits;
    other.info_hashes = InfoHashes::new(Some([0x5a; 20]), None).expect("a v1 hash");
    for (case, job) in [("parts", short), ("priorities", long), ("hashes", other)] {
        let storage = Arc::clone(&trial.storage) as Arc<dyn StoragePort>;
        assert_refused(suite.port.join(job, storage).await.err(), case);
    }
    assert!(trial.storage.writes().is_empty(), "a refused job wrote");
}

fn assert_refused(error: Option<ProtocolError>, case: &str) {
    let Some(ProtocolError::Failed(failure)) = error else {
        panic!("a job whose {case} do not fit its torrent was not refused");
    };
    assert_eq!(
        failure.retry,
        Retry::Fatal,
        "a misfit job's {case} refusal is retried"
    );
    assert_eq!(
        failure.kind,
        JobErrorKind::Internal,
        "a misfit job's {case} refusal blames another than Bitwire"
    );
}

async fn a_flush_that_fails_is_reported_by_leave(suite: &Suite<'_>) {
    let trial = suite.trial(31);
    let parts = trial.parts(&[]).await;
    let mut session = trial
        .join(trial.job(&parts, None, PieceSet::empty(suite.piece_count())))
        .await;
    next(session.as_mut(), "a piece").await;
    trial.storage.fail_flushes();
    let error = session.leave().await.expect_err("a failed flush is reported");
    assert_eq!(error.operation, "flush", "leave reported another failure");
}

async fn allowing_discovery_keeps_the_peers_given(suite: &Suite<'_>) {
    let trial = suite.trial(32);
    let parts = trial.parts(&[]).await;
    let job = SwarmJob {
        is_discovery_allowed: false,
        ..trial.job(&parts, None, PieceSet::empty(suite.piece_count()))
    };
    let mut session = trial.join(job).await;
    let first = next(session.as_mut(), "a piece").await;
    let SwarmEvent::PieceVerified(first) = first else {
        panic!("{first:?} before a piece");
    };
    session.allow_discovery();
    let mut verified = PieceSet::empty(suite.piece_count());
    verified.insert(first);
    let places = Places {
        parts: &parts,
        store: None,
    };
    let verified = trial.fetch_rest(session.as_mut(), places, verified).await;
    session.leave().await.expect("leave");
    assert!(verified.is_full(), "allowing discovery lost the given peers");
}
