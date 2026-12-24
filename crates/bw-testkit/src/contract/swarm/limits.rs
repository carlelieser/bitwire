//! Rates of 0, a full disk, a dropped `next_event`, and what is left of a
//! session after `leave` or a drop.

use std::sync::Arc;

use bw_core::ports::{StorageErrorKind, SwarmEvent};
use bw_core::torrent::PieceSet;
use futures_util::FutureExt as _;

use super::{Suite, fetch_all, next};

pub(super) async fn run(suite: &Suite<'_>) {
    a_download_rate_of_zero_fetches_nothing(suite).await;
    a_full_disk_stops_the_session(suite).await;
    a_dropped_event_loses_nothing(suite).await;
    nothing_is_left_after_leave_or_drop(suite).await;
}

async fn a_download_rate_of_zero_fetches_nothing(suite: &Suite<'_>) {
    let trial = suite.trial(20);
    let parts = trial.parts(&[]).await;
    let mut job = trial.job(&parts, None, PieceSet::empty(suite.piece_count()));
    job.down = Some(0);
    let mut session = trial.join(job).await;
    for _ in 0..8 {
        let event = session.next_event().await;
        assert!(
            matches!(event, SwarmEvent::Stats(_)),
            "moved at a rate of 0: {event:?}"
        );
    }
    assert!(trial.storage.writes().is_empty(), "wrote at a download rate of 0");
    session.set_rates(None, None);
    let verified = fetch_all(session.as_mut(), suite.piece_count()).await;
    session.leave().await.expect("leave");
    assert!(
        verified.is_full(),
        "a session freed from a rate of 0 did not finish"
    );
}

async fn a_full_disk_stops_the_session(suite: &Suite<'_>) {
    let trial = suite.trial(21);
    let parts = trial.parts(&[]).await;
    trial.storage.fail_writes();
    let mut session = trial
        .join(trial.job(&parts, None, PieceSet::empty(suite.piece_count())))
        .await;
    let event = next(session.as_mut(), "StorageFailed").await;
    session.leave().await.expect("leave");
    let SwarmEvent::StorageFailed(error) = event else {
        panic!("not a storage failure: {event:?}");
    };
    assert_eq!(error.kind, StorageErrorKind::NoSpace);
}

async fn a_dropped_event_loses_nothing(suite: &Suite<'_>) {
    let trial = suite.trial(22);
    let parts = trial.parts(&[]).await;
    trial.storage.hold();
    let mut session = trial
        .join(trial.job(&parts, None, PieceSet::empty(suite.piece_count())))
        .await;
    for _ in 0..3 {
        if let Some(event) = session.next_event().now_or_never() {
            assert!(
                matches!(event, SwarmEvent::Stats(_)),
                "an event while every write waits: {event:?}"
            );
        }
    }
    trial.storage.release();
    let verified = fetch_all(session.as_mut(), suite.piece_count()).await;
    session.leave().await.expect("leave");
    assert!(verified.is_full(), "a dropped next_event lost a piece");
}

async fn nothing_is_left_after_leave_or_drop(suite: &Suite<'_>) {
    let trial = suite.trial(23);
    let parts = trial.parts(&[]).await;
    let empty = PieceSet::empty(suite.piece_count());
    let mut session = trial.join(trial.job(&parts, None, empty.clone())).await;
    next(session.as_mut(), "a piece").await;
    session.leave().await.expect("leave");
    assert_eq!(Arc::strong_count(&trial.storage), 1, "storage held after leave");
    let session = trial.join(trial.job(&parts, None, empty)).await;
    drop(session);
    assert_eq!(Arc::strong_count(&trial.storage), 1, "storage held after a drop");
}
