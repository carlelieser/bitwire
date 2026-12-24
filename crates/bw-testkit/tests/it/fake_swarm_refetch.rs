//! A crash after a stored piece's slot is named and flushed, and before
//! the piece is durable (A-92): the slot is kept, and the piece is
//! fetched again into it.

use bw_core::ports::{StoragePort as _, SwarmEvent, SwarmSession};
use bw_core::torrent::PartStoreLayout;
use futures_util::FutureExt as _;

use crate::support::part_store::{Created, Run};
use crate::support::swarm::event;

/// Every event up to `Finished`, which the fake sends within 100.
fn until_finished(session: &mut dyn SwarmSession) -> Vec<SwarmEvent> {
    let mut seen = Vec::new();
    for _ in 0..100 {
        match event(session) {
            SwarmEvent::Stats(_) => {}
            SwarmEvent::Finished => return seen,
            other => seen.push(other),
        }
    }
    panic!("no Finished after 100 events: {seen:?}");
}

#[test]
fn a_crash_after_a_slot_is_flushed_and_before_its_piece_is_durable_fetches_into_it_again() {
    let run = Run::new();
    let checked = async {
        let store = run.create(Created::HeaderFlushed).await;
        let parts = run.parts().await;
        let mut session = run.join_with(store, &parts, &[]).await;
        let is_hashed = (0..100).any(|_| event(session.as_mut()) == SwarmEvent::PieceVerified(2));
        assert!(is_hashed, "piece 2 never hashed");
        run.storage
            .hold_flushes(parts[1].expect("the second file's part"));
        let waits = (0..10).any(|_| match session.next_event().now_or_never() {
            None => true,
            Some(SwarmEvent::Stats(_)) => false,
            Some(other) => panic!("{other:?} while piece 2's flush waits"),
        });
        assert!(waits, "piece 2's flush of the second file waits");
        drop(session);
        run.memory.crash();
        run.storage.release();
        let store = run.store().await;
        let start = PartStoreLayout::of(&run.torrent).header_len();
        assert_eq!(
            run.slots(store).await.slot(2),
            Some(start),
            "piece 2's slot, named"
        );
        let size = run.storage.size(&store).await.expect("the store's size");
        let mut session = run.join(store, &[]).await;
        let seen = until_finished(session.as_mut());
        let durable = SwarmEvent::Durable { pieces: vec![2] };
        assert!(
            seen.contains(&SwarmEvent::PieceVerified(2)),
            "piece 2 is fetched again: {seen:?}"
        );
        assert!(seen.contains(&durable), "piece 2 is made durable: {seen:?}");
        assert_eq!(run.slots(store).await.slot(2), Some(start), "into the same slot");
        let grown = run.storage.size(&store).await.expect("the store's size");
        assert_eq!(grown, size, "the store grew");
    };
    checked.now_or_never().expect("the fake never waits");
}
