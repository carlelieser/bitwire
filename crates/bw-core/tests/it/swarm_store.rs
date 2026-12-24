//! A swarm job's part store as a session reads it at join: the header
//! checked against the pieces the job holds, and any damage refused as
//! `internal` (A-87, A-89).

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::path::PartHandle;
use bw_core::ports::{ProtocolError, Retry, StoreSlots, SwarmJob};
use bw_core::torrent::{FilePriority, Metainfo, PartStoreLayout, PieceSet, SlotTable};
use bw_testkit::torrent::{TorrentBuilder, Version};

const LARGE: u64 = 1 << 30;

/// Files a and b share piece 1, b and c piece 2; b is skipped, so both
/// pieces keep bytes in the store.
fn job(have: &[u32]) -> (SwarmJob, Arc<Metainfo>) {
    let builder = TorrentBuilder::new("t", Version::V1)
        .file(&["a"], vec![1; 20_000])
        .file(&["b"], vec![2; 20_000])
        .file(&["c"], vec![3; 20_000]);
    let torrent = Arc::new(Metainfo::parse(&builder.build()).expect("parses"));
    let mut pieces = PieceSet::empty(u32::try_from(torrent.piece_count()).expect("few"));
    for piece in have {
        pieces.insert(*piece);
    }
    let job = SwarmJob {
        job: JobId::from_parts(1, 1),
        info_hashes: torrent.info_hashes(),
        torrent: Some(Arc::clone(&torrent)),
        parts: vec![Some(PartHandle::new(1)), None, Some(PartHandle::new(2))],
        part_store: Some(PartHandle::new(3)),
        priorities: vec![FilePriority::Normal, FilePriority::Skip, FilePriority::Normal],
        have: pieces,
        down: None,
        up: None,
        is_discovery_allowed: true,
    };
    (job, torrent)
}

/// A header naming `pieces`, in that slot order.
fn header(torrent: &Metainfo, pieces: &[u64]) -> Vec<u8> {
    let mut table = SlotTable::new(PartStoreLayout::of(torrent));
    for piece in pieces {
        table.take(*piece);
        table.name(*piece);
    }
    table.header()
}

fn assert_internal(read: Result<StoreSlots, ProtocolError>, case: &str) -> String {
    let Err(ProtocolError::Failed(failure)) = read else {
        panic!("{case}: not refused but {read:?}");
    };
    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::Internal, Retry::Fatal),
        "{case}"
    );
    failure.message
}

#[test]
fn a_header_missing_a_verified_piece_is_internal() {
    let (job, torrent) = job(&[1, 2]);
    let read = job.store_slots(&torrent, &header(&torrent, &[2]), LARGE);
    let message = assert_internal(read, "piece 1 has no slot");
    assert_eq!(message, "the part store has no slot for verified piece 1");
}

#[test]
fn a_store_without_a_header_is_new_only_while_nothing_is_verified() {
    let (fresh, torrent) = job(&[]);
    let layout = PartStoreLayout::of(&torrent);
    let read = fresh.store_slots(&torrent, &[], 0);
    assert_eq!(read, Ok(StoreSlots::New(SlotTable::new(layout))), "a new store");
    let (verified, _) = job(&[0]);
    assert_internal(
        verified.store_slots(&torrent, &[], 0),
        "no header with piece 0 verified",
    );
}

#[test]
fn a_damaged_header_is_internal() {
    let (job, torrent) = job(&[]);
    let mut unmarked = header(&torrent, &[]);
    unmarked[0] ^= 1;
    let message = assert_internal(job.store_slots(&torrent, &unmarked, LARGE), "unmarked");
    assert_eq!(message, "the part store's header has no mark");
}

#[test]
fn a_named_slot_of_a_piece_not_verified_is_kept() {
    let (job, torrent) = job(&[2]);
    let read = job.store_slots(&torrent, &header(&torrent, &[2, 1]), LARGE);
    let Ok(StoreSlots::Named(slots)) = read else {
        panic!("a header with a slot named for a missing piece: {read:?}");
    };
    assert!(slots.is_named(1), "piece 1's slot, named before a crash");
}
