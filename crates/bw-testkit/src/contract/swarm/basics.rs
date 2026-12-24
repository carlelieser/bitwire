//! Joining: with every part, holding every piece, holding some, joining
//! again, and joining for metadata by every hash or by v1's alone.

use std::sync::Arc;

use bw_core::path::PartHandle;
use bw_core::ports::{StoragePort as _, SwarmEvent};
use bw_core::torrent::{InfoHashes, Metainfo, PieceSet};

use super::checks::{pieces, to_index};
use super::{Suite, Trial, fetch_all, next};

pub(super) async fn run(suite: &Suite<'_>) {
    fetches_every_piece_into_the_parts(suite).await;
    holding_every_piece_finishes_without_fetching(suite).await;
    holding_some_pieces_fetches_only_the_rest(suite).await;
    joining_again_fetches_only_what_is_missing(suite).await;
    joining_without_metadata_is_given_it(suite, suite.torrent().info_hashes(), 5).await;
    if let Some(v1) = suite.torrent().info_hashes().v1() {
        let by_v1 = InfoHashes::new(Some(v1), None).expect("a v1 hash");
        joining_without_metadata_is_given_it(suite, by_v1, 6).await;
    }
}

async fn fetches_every_piece_into_the_parts(suite: &Suite<'_>) {
    let trial = suite.trial(1);
    let parts = trial.parts(&[]).await;
    let mut session = trial
        .join(trial.job(&parts, None, PieceSet::empty(suite.piece_count())))
        .await;
    let verified = fetch_all(session.as_mut(), suite.piece_count()).await;
    session.leave().await.expect("leave");
    assert!(
        verified.is_full(),
        "finished holding {} of {} pieces",
        verified.count(),
        suite.piece_count()
    );
    for (file, part) in parts.iter().enumerate() {
        let Some(part) = part else { continue };
        let content = trial.content(file);
        let read = trial.storage.read_at(part, 0..content.len() as u64).await;
        assert_eq!(
            read.expect("read_at").as_ref(),
            content,
            "file {file} holds other bytes"
        );
    }
    trial.check_writes(&parts, None).await;
}

async fn holding_every_piece_finishes_without_fetching(suite: &Suite<'_>) {
    let trial = suite.trial(2);
    let parts = trial.parts(&[]).await;
    let mut session = trial
        .join(trial.job(&parts, None, PieceSet::full(suite.piece_count())))
        .await;
    let event = next(session.as_mut(), "Finished").await;
    assert_eq!(event, SwarmEvent::Finished, "a complete job fetched again");
    session.leave().await.expect("leave");
    assert!(trial.storage.writes().is_empty(), "a complete job wrote");
}

/// The first half of the pieces, written into the parts.
async fn write_first_half(trial: &Trial<'_>, parts: &[Option<PartHandle>]) -> PieceSet {
    let torrent = trial.suite.torrent();
    let mut have = PieceSet::empty(trial.suite.piece_count());
    for piece in 0..trial.suite.piece_count() / 2 {
        for span in torrent.spans_of_piece(u64::from(piece)) {
            let part = parts[span.file].expect("every file has a part");
            let range = to_index(span.range.start)..to_index(span.range.end);
            let bytes = trial.content(span.file)[range].to_vec();
            let written = trial
                .suite
                .fixture
                .storage
                .write_at(&part, span.range.start, bytes.into());
            written.await.expect("write_at");
        }
        have.insert(piece);
    }
    have
}

async fn holding_some_pieces_fetches_only_the_rest(suite: &Suite<'_>) {
    let trial = suite.trial(3);
    let parts = trial.parts(&[]).await;
    let have = write_first_half(&trial, &parts).await;
    let mut session = trial.join(trial.job(&parts, None, have.clone())).await;
    let verified = fetch_all(session.as_mut(), suite.piece_count()).await;
    session.leave().await.expect("leave");
    let missing: Vec<u32> = (0..suite.piece_count())
        .filter(|piece| !have.contains(*piece))
        .collect();
    assert_eq!(
        pieces(&verified),
        missing,
        "a held piece fetched, or a missing one not"
    );
    for piece in 0..suite.piece_count() {
        let on_disk = trial.piece_on_disk(&parts, None, piece).await;
        assert_eq!(
            on_disk,
            trial.expected_piece(piece),
            "piece {piece} holds other bytes"
        );
    }
}

async fn joining_again_fetches_only_what_is_missing(suite: &Suite<'_>) {
    let trial = suite.trial(4);
    let parts = trial.parts(&[]).await;
    let count = suite.piece_count();
    let mut session = trial.join(trial.job(&parts, None, PieceSet::empty(count))).await;
    let mut have = PieceSet::empty(count);
    while have.count() < count.div_ceil(2) {
        match next(session.as_mut(), "a piece").await {
            SwarmEvent::PieceVerified(piece) => assert!(have.insert(piece), "verified twice"),
            SwarmEvent::PieceFailed(_) => {}
            other => panic!("unexpected event while fetching: {other:?}"),
        }
    }
    session.leave().await.expect("leave");
    let mut session = trial.join(trial.job(&parts, None, have.clone())).await;
    let verified = fetch_all(session.as_mut(), count).await;
    session.leave().await.expect("leave");
    for piece in verified.iter() {
        assert!(have.insert(piece), "piece {piece} fetched by both sessions");
    }
    assert!(have.is_full(), "the second session left pieces missing");
}

async fn joining_without_metadata_is_given_it(suite: &Suite<'_>, named: InfoHashes, number: u64) {
    let trial = suite.trial(number);
    let mut job = trial.job(&[], None, PieceSet::empty(0));
    job.info_hashes = named;
    job.torrent = None;
    job.priorities.clear();
    let mut session = trial.join(job).await;
    let SwarmEvent::Metadata(info) = next(session.as_mut(), "Metadata").await else {
        panic!("a session without metadata was not given it");
    };
    session.leave().await.expect("leave");
    let fetched = Metainfo::from_fetched_info(&info, &named).expect("metadata of the named torrent");
    let expected: &Arc<Metainfo> = &suite.fixture.torrent;
    assert_eq!(
        fetched.info_hashes(),
        expected.info_hashes(),
        "metadata of another torrent"
    );
    assert_eq!(fetched.files(), expected.files(), "metadata with other files");
}
