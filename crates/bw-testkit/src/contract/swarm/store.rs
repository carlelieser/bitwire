//! The part store: a skipped file's bytes in a piece it shares with a
//! selected file are kept there, in a slot taken when the piece is first
//! written and named in the header once its bytes are flushed, so the
//! piece is whole on disk, is served to peers, and gives the file those
//! bytes once it is selected.

use bw_core::job::JobErrorKind;
use bw_core::path::PartHandle;
use bw_core::ports::{ProtocolError, Retry, StoragePort as _, SwarmEvent, SwarmJob};
use bw_core::torrent::{PartStoreLayout, PieceSet};
use bytes::Bytes;

use super::checks::pieces;
use super::{MAX_STATS, Suite, Trial, naming, next};

pub(super) async fn run(suite: &Suite<'_>) {
    let torrent = suite.torrent();
    let layout = PartStoreLayout::of(torrent);
    let skipped = (0..torrent.files().len()).find(|&file| {
        let pieces = torrent.pieces_of_file(file);
        pieces.into_iter().any(|piece| layout.is_shared(piece))
    });
    match skipped {
        Some(skipped) => {
            skipped_then_selected(suite, skipped).await;
            naming::a_slot_is_named_after_its_bytes_are_flushed(suite, skipped).await;
            a_damaged_store_fails_as_internal(suite, skipped).await;
        }
        None => assert!(layout.is_empty(), "a shared piece without a file in it"),
    }
}

/// A store whose header lost its mark is damage to Bitwire's records: the
/// session fails as `internal`, never retried, and writes nothing.
async fn a_damaged_store_fails_as_internal(suite: &Suite<'_>, skipped: usize) {
    let trial = suite.trial(12);
    let parts = trial.parts(&[skipped]).await;
    let store = trial.part_store().await;
    let storage = &suite.fixture.storage;
    let unmarked = storage.write_at(&store, 0, Bytes::from_static(b"XWPS")).await;
    unmarked.expect("write over the mark");
    storage.flush(&store).await.expect("flush the damage");
    let job = trial.job(&parts, Some(store), PieceSet::empty(suite.piece_count()));
    let mut session = trial.join(job).await;
    let event = next(session.as_mut(), "Failed").await;
    let SwarmEvent::Failed(ProtocolError::Failed(failure)) = event else {
        panic!("a damaged part store gave {event:?}");
    };
    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::Internal, Retry::Fatal),
        "a damaged part store is not internal"
    );
    assert_eq!(trial.storage.writes(), [], "a write with a damaged part store");
}

/// Skips `skipped`, fetches, serves an edge piece, then selects it.
async fn skipped_then_selected(suite: &Suite<'_>, skipped: usize) {
    let trial = suite.trial(10);
    let mut parts = trial.parts(&[skipped]).await;
    let store = trial.part_store().await;
    let empty = PieceSet::empty(suite.piece_count());
    let mut session = trial.join(trial.job(&parts, Some(store), empty)).await;
    let verified = trial.fetch_all(session.as_mut(), &parts, Some(store)).await;
    session.leave().await.expect("leave");
    let wanted = trial.wanted(&parts);
    assert_eq!(
        pieces(&verified),
        pieces(&wanted),
        "not the pieces of the files with parts"
    );
    for piece in verified.iter() {
        let on_disk = trial.piece_on_disk(&parts, Some(store), piece).await;
        assert_eq!(
            on_disk,
            trial.expected_piece(piece),
            "piece {piece} is not whole on disk"
        );
    }
    trial.check_writes(&parts, Some(store)).await;
    let stored = verified.iter().filter(|&piece| trial.is_stored(&parts, piece));
    is_compact(&trial, store, stored.count()).await;
    serves_an_edge_piece(&trial, trial.job(&parts, Some(store), verified.clone())).await;
    parts[skipped] = Some(selected(&trial, skipped, store, &verified).await);
    let mut session = trial.join(trial.job(&parts, Some(store), verified)).await;
    trial.fetch_all(session.as_mut(), &parts, Some(store)).await;
    session.leave().await.expect("leave");
    let content = trial.content(skipped);
    let part = parts[skipped].expect("selected");
    let read = trial.storage.read_at(&part, 0..content.len() as u64).await;
    assert_eq!(
        read.expect("read_at").as_ref(),
        content,
        "the selected file lost its edge bytes"
    );
}

/// The store holds a slot for each of the `stored` verified pieces written
/// to it, the lowest ones, and nothing past them.
async fn is_compact(trial: &Trial<'_>, store: PartHandle, stored: usize) {
    let torrent = trial.suite.torrent();
    let slots = trial.slots(store).await;
    assert_eq!(slots.taken(), stored, "not one slot per stored piece");
    let end = slots.layout().header_len() + slots.taken() as u64 * torrent.piece_length();
    let writes = trial.storage.writes();
    let past = writes
        .iter()
        .find(|(part, range)| *part == store && range.end > end);
    assert_eq!(past, None, "a write past the slots taken");
}

/// What the core does when a skipped file is selected: a part for it,
/// with the bytes the store holds for its verified pieces moved in.
async fn selected(trial: &Trial<'_>, file: usize, store: PartHandle, have: &PieceSet) -> PartHandle {
    let torrent = trial.suite.torrent();
    let part = trial
        .prepare(&format!("{file}"), torrent.files()[file].size)
        .await;
    let storage = &trial.suite.fixture.storage;
    for span in trial.slots(store).await.spans_of_file(torrent, file) {
        if !have.contains(u32::try_from(span.piece).expect("bounded piece count")) {
            continue;
        }
        let bytes = storage.read_at(&store, span.store).await.expect("read the store");
        storage
            .write_at(&part, span.file.start, bytes)
            .await
            .expect("write the file");
    }
    part
}

/// A peer asks `job`'s session for a verified piece shared with the
/// skipped file: nothing goes while the upload rate is 0, then the whole
/// piece does.
async fn serves_an_edge_piece(trial: &Trial<'_>, mut job: SwarmJob) {
    let slots = trial.slots(job.part_store.expect("a part store")).await;
    let edge = job
        .have
        .iter()
        .find(|&piece| slots.slot(u64::from(piece)).is_some());
    let edge = edge.expect("a verified piece shared with the skipped file");
    job.up = Some(0);
    let mut session = trial.join(job).await;
    trial.suite.leecher.request(trial.job, edge);
    for _ in 0..8 {
        let event = session.next_event().await;
        let is_quiet = matches!(event, SwarmEvent::Stats(_) | SwarmEvent::Finished);
        assert!(is_quiet, "unexpected event while seeding: {event:?}");
    }
    let sent = trial.suite.leecher.received(trial.job, edge);
    assert_eq!(sent, None, "a piece went out at an upload rate of 0");
    session.set_rates(None, None);
    for _ in 0..MAX_STATS {
        if trial.suite.leecher.received(trial.job, edge).is_some() {
            break;
        }
        session.next_event().await;
    }
    session.leave().await.expect("leave");
    let sent = trial.suite.leecher.received(trial.job, edge);
    assert_eq!(
        sent,
        Some(trial.expected_piece(edge)),
        "the edge piece went out wrong or not at all"
    );
}
