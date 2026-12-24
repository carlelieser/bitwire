//! The fake swarm's part store across a crash: a slot whose name was not
//! yet flushed holds none of its piece's bytes and is taken again (A-43);
//! a store cut short in its creation is new or damaged, never anything
//! else (A-89); and a header that lost a verified piece fails as
//! `internal`.

use bw_core::ports::{StoragePort as _, SwarmEvent};
use bw_core::torrent::PartStoreLayout;
use bytes::Bytes;
use futures_util::FutureExt as _;

use crate::support::part_store::{Created, Run, assert_internal};
use crate::support::swarm::{event, pieces};

/// The header's prefix: below it sits the count, at it slot 0's entry.
const PREFIX: u64 = 10;

/// Where a crash stops the naming of piece 2's slot: writes to the store
/// that start below `below` wait, and with `is_written` the first of them
/// lands and the flush after it waits instead.
#[derive(Clone, Copy, Debug)]
struct Window {
    below: u64,
    is_written: bool,
}

async fn crash_while_naming(run: &Run, window: Window) {
    let store = run.create(Created::HeaderFlushed).await;
    run.storage.hold_below(store, window.below);
    let mut session = run.join(store, &[]).await;
    assert!(
        session.next_event().now_or_never().is_none(),
        "the slot's name waits to be written"
    );
    if window.is_written {
        run.storage.hold_flushes(store);
        assert!(
            session.next_event().now_or_never().is_none(),
            "the slot's name waits to be flushed"
        );
    }
    drop(session);
    run.memory.crash();
    run.storage.release();
}

#[test]
fn a_crash_while_a_slot_is_named_leaves_it_empty_and_takes_it_again() {
    let header = PartStoreLayout::of(&Run::new().torrent).header_len();
    let windows = [
        Window {
            below: header,
            is_written: false,
        },
        Window {
            below: header,
            is_written: true,
        },
        Window {
            below: PREFIX,
            is_written: false,
        },
        Window {
            below: PREFIX,
            is_written: true,
        },
    ];
    for window in windows {
        let run = Run::new();
        let checked = refetches_after(&run, window);
        checked.now_or_never().expect("the fake never waits");
    }
}

/// After a crash in `window`, the slot is not counted and holds none of
/// piece 2's bytes, and piece 2 is fetched again into it.
async fn refetches_after(run: &Run, window: Window) {
    crash_while_naming(run, window).await;
    let store = run.store().await;
    let slots = run.slots(store).await;
    let case = format!("{window:?}");
    assert_eq!(
        slots.taken(),
        0,
        "{case}: a slot counted before its count was flushed"
    );
    let start = slots.layout().header_len();
    let size = run.storage.size(&store).await.expect("the store's size");
    assert!(
        size <= start,
        "{case}: piece 2's bytes entered its slot before it was named"
    );
    let mut session = run.join(store, &[]).await;
    let (seen, last) = pieces(session.as_mut());
    let fetched = [SwarmEvent::PieceVerified(2), SwarmEvent::PieceVerified(3)];
    assert_eq!(
        (seen.as_slice(), last),
        (&fetched[..], SwarmEvent::Finished),
        "{case}: piece 2 is fetched again"
    );
    assert_eq!(
        run.slots(store).await.slot(2),
        Some(start),
        "{case}: the slot taken again"
    );
}

#[test]
fn a_store_cut_short_in_its_creation_is_new_or_internal() {
    for created in [Created::Opened, Created::HeaderWritten, Created::HeaderFlushed] {
        for have in [&[][..], &[2]] {
            let run = Run::new();
            let checked = async {
                run.create(created).await;
                run.memory.crash();
                let store = run.store().await;
                let mut session = run.join(store, have).await;
                let case = format!("{created:?} with {have:?} verified");
                if have.is_empty() {
                    let (seen, last) = pieces(session.as_mut());
                    assert_eq!(seen.len(), 2, "{case}: fetched as new");
                    assert_eq!(last, SwarmEvent::Finished, "{case}");
                } else {
                    assert_internal(event(session.as_mut()), &case);
                }
            };
            checked.now_or_never().expect("the fake never waits");
        }
    }
}

#[test]
fn a_header_that_lost_a_verified_piece_fails_as_internal() {
    let run = Run::new();
    let checked = async {
        let store = run.create(Created::HeaderFlushed).await;
        let mut session = run.join(store, &[]).await;
        let (seen, _) = pieces(session.as_mut());
        assert!(seen.contains(&SwarmEvent::PieceVerified(2)), "piece 2 fetched");
        session.leave().await.expect("leave");
        let unnamed = run.storage.write_at(&store, 6, Bytes::from_static(&[0; 4])).await;
        unnamed.expect("zero the count");
        let mut session = run.join(store, &[2, 3]).await;
        assert_internal(event(session.as_mut()), "piece 2 has no slot");
    };
    checked.now_or_never().expect("the fake never waits");
}
