//! A piece is recorded verified only once it is durable (A-90): a crash
//! after its hash passed and before the flush that makes it durable
//! leaves it unrecorded, and the next session fetches it again.

use std::sync::Arc;

use bw_core::ports::{StoragePort, SwarmEvent, SwarmPort as _, SwarmSession};
use bw_core::torrent::{FilePriority, PieceSet};
use bw_testkit::fakes::{FakeSwarm, Script, WatchedStorage};
use bw_testkit::torrent::Version;
use futures_util::FutureExt as _;

use crate::support::swarm::{builder, contents, job, pieces, prepare, storage};

const PRIORITIES: [FilePriority; 2] = [FilePriority::Skip, FilePriority::Normal];

/// What the core does with a session's events: it records a piece
/// verified only from the events that say it is durable.
fn record(have: &mut PieceSet, event: &SwarmEvent) {
    for piece in event.durable_pieces() {
        have.insert(*piece);
    }
}

/// Takes and records events until `is_done` says so of one, or of none
/// waiting; whether that came within 100 events.
fn record_until(
    session: &mut dyn SwarmSession,
    recorded: &mut PieceSet,
    is_done: impl Fn(Option<&SwarmEvent>) -> bool,
) -> bool {
    (0..100).any(|_| {
        let next = session.next_event().now_or_never();
        if let Some(event) = &next {
            record(recorded, event);
        }
        is_done(next.as_ref())
    })
}

#[test]
fn a_crash_before_a_piece_is_durable_leaves_it_unrecorded() {
    let swarm = FakeSwarm::default();
    let torrent = swarm.seed(&builder(Version::V1).build(), &contents(), Script::default());
    let memory = storage();
    let storage = WatchedStorage::new(Arc::clone(&memory) as Arc<dyn StoragePort>);
    let checked = async {
        let parts = prepare(storage.as_ref(), &torrent, &PRIORITIES).await;
        let fresh = job(&torrent, &parts, PRIORITIES.to_vec());
        let mut recorded = fresh.have.clone();
        let shared = Arc::clone(&storage) as Arc<dyn StoragePort>;
        let mut session: Box<dyn SwarmSession> = swarm.join(fresh, shared).await.expect("join");
        let is_hashed = record_until(session.as_mut(), &mut recorded, |next| {
            next == Some(&SwarmEvent::PieceVerified(3))
        });
        assert!(is_hashed, "piece 3 never hashed");
        storage.hold_flushes(parts[1].expect("the second file's part"));
        let waits = record_until(session.as_mut(), &mut recorded, |next| next.is_none());
        assert!(waits, "the flush waits");
        drop(session);
        memory.crash();
        storage.release();
        assert!(!recorded.contains(3), "piece 3 recorded before it was durable");
        let parts = prepare(storage.as_ref(), &torrent, &PRIORITIES).await;
        let mut again = job(&torrent, &parts, PRIORITIES.to_vec());
        again.have = recorded;
        let shared = Arc::clone(&storage) as Arc<dyn StoragePort>;
        let mut session = swarm.join(again, shared).await.expect("join again");
        let (seen, last) = pieces(session.as_mut());
        assert_eq!(
            (seen.as_slice(), last),
            (&[SwarmEvent::PieceVerified(3)][..], SwarmEvent::Finished),
            "piece 3 is fetched again"
        );
    };
    checked.now_or_never().expect("the fake never waits");
}
