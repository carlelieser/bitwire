//! The part store: a skipped file's bytes in a piece it shares with a
//! selected file are kept there, so the piece is whole on disk, is served
//! to peers, and gives the file those bytes once it is selected.

use bw_core::path::PartHandle;
use bw_core::ports::{StoragePort as _, SwarmEvent};
use bw_core::torrent::{PartStoreLayout, PieceSet};

use super::checks::pieces;
use super::{MAX_STATS, Suite, Trial, fetch_all};

pub(super) async fn run(suite: &Suite<'_>) {
    let torrent = suite.torrent();
    let layout = PartStoreLayout::of(torrent);
    let skipped = (0..torrent.files().len()).find(|&file| !layout.spans_of_file(torrent, file).is_empty());
    match skipped {
        Some(skipped) => skipped_then_selected(suite, skipped).await,
        None => assert!(layout.is_empty(), "a shared piece without a file in it"),
    }
}

/// Skips `skipped`, fetches, serves an edge piece, then selects it.
async fn skipped_then_selected(suite: &Suite<'_>, skipped: usize) {
    let trial = suite.trial(10);
    let mut parts = trial.parts(&[skipped]).await;
    let store = trial.part_store().await;
    let empty = PieceSet::empty(suite.piece_count());
    let mut session = trial.join(trial.job(&parts, Some(store), empty)).await;
    let verified = fetch_all(session.as_mut(), suite.piece_count()).await;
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
    trial.check_writes(&parts, Some(store));
    serves_an_edge_piece(&trial, &parts, store, &verified).await;
    parts[skipped] = Some(selected(&trial, skipped, store, &verified).await);
    let mut session = trial.join(trial.job(&parts, Some(store), verified)).await;
    fetch_all(session.as_mut(), suite.piece_count()).await;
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

/// What the core does when a skipped file is selected: a part for it,
/// with the bytes the store holds for its verified pieces moved in.
async fn selected(trial: &Trial<'_>, file: usize, store: PartHandle, have: &PieceSet) -> PartHandle {
    let torrent = trial.suite.torrent();
    let part = trial
        .prepare(&format!("{file}"), torrent.files()[file].size)
        .await;
    let storage = &trial.suite.fixture.storage;
    for span in PartStoreLayout::of(torrent).spans_of_file(torrent, file) {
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

/// A peer asks for a piece shared with the skipped file: nothing goes
/// while the upload rate is 0, then the whole piece does.
async fn serves_an_edge_piece(
    trial: &Trial<'_>,
    parts: &[Option<PartHandle>],
    store: PartHandle,
    have: &PieceSet,
) {
    let torrent = trial.suite.torrent();
    let layout = PartStoreLayout::of(torrent);
    let edge = have.iter().find(|&piece| layout.slot(u64::from(piece)).is_some());
    let edge = edge.expect("a verified piece shared with the skipped file");
    let mut job = trial.job(parts, Some(store), have.clone());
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
