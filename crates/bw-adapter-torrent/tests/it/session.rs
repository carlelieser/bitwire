//! Two libtorrent sessions on 127.0.0.1, with no discovery: the seeder's
//! pieces reach the leecher's parts through each one's core storage, for
//! v1, v2, and hybrid torrents; a full disk stops a torrent with the
//! storage's own error; and a session that ends, even mid-transfer, leaves
//! no thread or worker behind.

use std::sync::Arc;

use bw_adapter_torrent::session::{Alert, Session, Settings};
use bw_core::ports::{StorageErrorKind, StoragePort as _};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, Transfer, contents, tick, torrent, until};

async fn moves_between_two_sessions(version: Version) {
    let transfer = Transfer::start(version, |_| {}).await;

    transfer.finish().await;

    let written: Vec<_> = transfer.leeching.parts.iter().flatten().copied().collect();
    for (part, expected) in written.into_iter().zip(contents()) {
        let end = u64::try_from(expected.len()).expect("small");
        let got = transfer.leeching.storage.read_at(&part, 0..end).await;
        assert_eq!(got.expect("read").as_ref(), expected.as_slice());
    }
    let (seeding, leeching) = transfer.end().await;
    // Only the test holds the storages: libtorrent's thread, which owned the
    // sessions' hosts, and every disk worker have ended.
    assert_eq!(Arc::strong_count(&seeding.watched), 1);
    assert_eq!(Arc::strong_count(&leeching.watched), 1);
}

#[tokio::test]
async fn a_v1_torrent_moves_between_two_sessions() {
    moves_between_two_sessions(Version::V1).await;
}

#[tokio::test]
async fn a_v2_torrent_moves_between_two_sessions() {
    moves_between_two_sessions(Version::V2).await;
}

#[tokio::test]
async fn a_hybrid_torrent_moves_between_two_sessions() {
    moves_between_two_sessions(Version::Hybrid).await;
}

#[tokio::test]
async fn an_ended_session_leaves_nothing_running() {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let session = Session::start(&Settings::loopback()).await.expect("starts");
    seeding.add(&session, &[]).await;

    session.shutdown().await;

    assert_eq!(Arc::strong_count(&seeding.watched), 1);
}

#[tokio::test]
async fn a_full_disk_stops_the_torrent_with_the_storages_error() {
    let transfer = Transfer::start(Version::V1, |side| side.storage.fill_disk()).await;

    let stopped = until(&transfer.leecher, "stopped torrent", |alert| match alert {
        Alert::Error(torrent, _) => Some(*torrent),
        _ => None,
    })
    .await;

    assert_eq!(stopped, transfer.id);
    let failure = transfer
        .leecher
        .storage_failure(transfer.id)
        .expect("the write failed");
    assert_eq!(failure.kind, StorageErrorKind::NoSpace);
    let (_, leeching) = transfer.end().await;
    assert_eq!(Arc::strong_count(&leeching.watched), 1);
}

#[tokio::test]
async fn a_failed_flush_is_the_torrents_storage_failure() {
    let transfer = Transfer::start(Version::V1, |side| side.watched.fail_flushes()).await;

    // A finished torrent flushes its parts and lets go of them.
    transfer.finish().await;
    let mut ticks = 0;
    let failure = loop {
        if let Some(failure) = transfer.leecher.storage_failure(transfer.id) {
            break failure;
        }
        for alert in transfer.leecher.alerts().await {
            if alert == Alert::Tick {
                tick(&mut ticks, "flush failure");
            }
        }
    };

    assert_eq!(failure.operation, "flush");
    transfer.end().await;
}

#[tokio::test]
async fn ending_a_session_mid_transfer_leaves_nothing_running() {
    let transfer = Transfer::start(Version::Hybrid, |_| {}).await;
    let id = transfer.id;
    until(&transfer.leecher, "finished piece", |alert| match alert {
        Alert::PieceFinished(torrent, _) if *torrent == id => Some(()),
        _ => None,
    })
    .await;

    let (seeding, leeching) = transfer.end().await;

    assert_eq!(Arc::strong_count(&leeching.watched), 1);
    assert_eq!(Arc::strong_count(&seeding.watched), 1);
}
