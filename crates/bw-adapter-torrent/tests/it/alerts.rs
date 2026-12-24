//! A session's alerts read from two threads at once: each alert reaches
//! one reader, whole, once. libtorrent frees the alerts of one pop at the
//! next, so the bridge copies them out under a lock.

use std::sync::{Arc, Mutex};

use bw_adapter_torrent::session::{Alert, Session};
use bw_core::torrent::PieceSet;
use bw_testkit::torrent::Version;

use crate::support::session::{Transfer, tick};

/// Reads `session`'s alerts until every piece of the torrent is in
/// `finished`, adding the ones this reader sees.
async fn read(session: Arc<Session>, finished: Arc<Mutex<PieceSet>>) {
    let mut ticks = 0;
    while !finished.lock().expect("finished lock").is_full() {
        for alert in session.alerts().await {
            match alert {
                Alert::PieceFinished(_, piece) => {
                    let is_new = finished.lock().expect("finished lock").insert(piece);
                    assert!(is_new, "piece {piece} finished twice");
                }
                Alert::Tick => tick(&mut ticks, "transfer"),
                Alert::HashFailed(_, piece) => panic!("piece {piece} hashed wrong"),
                Alert::Error(_, message) => panic!("a torrent stopped: {message}"),
                _ => {}
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn alerts_read_on_two_threads_at_once_each_come_once() {
    let transfer = Transfer::start(Version::V1, |_| {}).await;
    let leecher = Arc::new(transfer.leecher);
    let finished = Arc::new(Mutex::new(PieceSet::empty(transfer.leeching.pieces())));

    let readers: Vec<_> = (0..2)
        .map(|_| tokio::spawn(read(Arc::clone(&leecher), Arc::clone(&finished))))
        .collect();
    for reader in readers {
        reader.await.expect("a reader ended");
    }

    let leecher = Arc::into_inner(leecher).expect("the readers let go of the session");
    leecher.shutdown().await;
    transfer.seeder.shutdown().await;
}
