//! Two libtorrent sessions on 127.0.0.1, with no discovery: the seeder's
//! pieces reach the leecher's parts through each one's core storage, for
//! v1, v2, and hybrid torrents; a full disk stops a torrent with the
//! storage's own error; a flush that fails when a torrent is left or the
//! session ends is the torrent's storage failure; a torrent removed for
//! its parts to be deleted writes nothing after; and a session that ends,
//! even mid-transfer, leaves no thread or worker behind.

use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;

use bw_adapter_torrent::session::{Alert, Session, Settings};
use bw_core::ports::{StorageErrorKind, StoragePort as _};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, Transfer, clock, contents, tick, torrent, until};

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
    let session = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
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

#[tokio::test]
async fn a_flush_that_fails_on_leaving_is_the_torrents_storage_failure() {
    let transfer = Transfer::start(Version::V1, |_| {}).await;
    transfer.first_piece().await;
    transfer.leeching.watched.fail_flushes();

    let left = transfer.leecher.remove(transfer.id).await;

    assert_eq!(left.expect_err("the flush failed").operation, "flush");
    transfer.end().await;
}

#[tokio::test]
async fn a_flush_that_fails_at_shutdown_is_the_torrents_storage_failure() {
    let transfer = Transfer::start(Version::V1, |side| side.watched.fail_flushes()).await;
    transfer.first_piece().await;
    let Transfer {
        seeder, leecher, id, ..
    } = transfer;

    let failures = leecher.shutdown().await;

    let failed: Vec<_> = failures
        .iter()
        .map(|(torrent, error)| (*torrent, error.operation))
        .collect();
    assert_eq!(failed, [(id, "flush")]);
    seeder.shutdown().await;
}

/// Ticks a removed torrent's storage is watched for a late write; one
/// still queued lands within the first few.
const WATCHED_TICKS: u32 = 30;

#[tokio::test]
async fn a_torrent_removed_for_deletion_writes_nothing_after_its_removal() {
    let transfer = Transfer::start(Version::Hybrid, |_| {}).await;
    transfer.first_piece().await;
    transfer.hold_a_write().await;
    let watched = &transfer.leeching.watched;

    {
        let removing = transfer.leecher.remove_for_deletion(transfer.id);
        tokio::pin!(removing);
        // Polled once: a removal that does not wait for the held write is
        // done at once, and the write lands after it.
        let is_done = poll_fn(|context| Poll::Ready(removing.as_mut().poll(context).is_ready())).await;
        if !is_done {
            watched.release();
            removing.await;
        }
    }
    // Here the core deletes the torrent's parts.
    let landed = watched.writes().len();
    watched.release();
    let mut ticks = 0;
    while ticks < WATCHED_TICKS {
        for alert in transfer.leecher.alerts().await {
            if alert == Alert::Tick {
                tick(&mut ticks, "watch");
            }
        }
    }

    assert_eq!(
        watched.writes().len(),
        landed,
        "no write landed after the removal"
    );
    transfer.end().await;
}
