//! A runtime that ends while its tasks hold sessions mid-transfer, one
//! write waiting on the storage: the runtime's drop returns, and each
//! session's network thread ends and lets go of the storage, though no
//! task is left to shut it down and the write never finishes.

use std::sync::Arc;

use bw_adapter_torrent::session::Alert;
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::Version;
use tokio::sync::{oneshot, watch};

use crate::support::session::{Transfer, tick, until, within_ticks};

/// What the test keeps of a transfer its task holds.
struct Kept {
    ended: [watch::Receiver<bool>; 2],
    storages: [Arc<MemoryStorage>; 2],
}

/// Holds the leecher's writes, and waits until one is waiting.
async fn hold_a_write(transfer: &Transfer) {
    let watched = &transfer.leeching.watched;
    watched.hold();
    let before = watched.calls();
    let mut ticks = 0;
    while watched.calls() == before {
        for alert in transfer.leecher.alerts().await {
            if alert == Alert::Tick {
                tick(&mut ticks, "held write");
            }
        }
    }
}

/// Starts a transfer in a task that holds it forever, and hands back what
/// the test keeps once a piece has moved.
async fn hold_a_transfer() -> Kept {
    let (sender, kept) = oneshot::channel();
    tokio::spawn(async move {
        let transfer = Transfer::start(Version::Hybrid, |_| {}).await;
        let id = transfer.id;
        until(&transfer.leecher, "finished piece", |alert| match alert {
            Alert::PieceFinished(torrent, _) if *torrent == id => Some(()),
            _ => None,
        })
        .await;
        hold_a_write(&transfer).await;
        let ended = [transfer.leecher.ended(), transfer.seeder.ended()];
        let storages = [
            Arc::clone(&transfer.leeching.storage),
            Arc::clone(&transfer.seeding.storage),
        ];
        let _ = sender.send(Kept { ended, storages });
        std::future::pending::<()>().await;
        drop(transfer);
    });
    kept.await.expect("the transfer started")
}

#[test]
fn dropping_the_runtime_mid_transfer_ends_its_sessions() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime");
    let kept = runtime.block_on(hold_a_transfer());
    let (dropped, is_dropped) = oneshot::channel();
    std::thread::spawn(move || {
        drop(runtime);
        let _ = dropped.send(());
    });

    let checking = tokio::runtime::Runtime::new().expect("a runtime");
    let Kept { ended, storages } = kept;
    checking
        .block_on(within_ticks("dropped runtime", is_dropped))
        .expect("the runtime was dropped");
    for mut ended in ended {
        let is_ended = within_ticks("ended session", async move {
            ended.wait_for(|is_ended| *is_ended).await.is_ok()
        });
        assert!(checking.block_on(is_ended), "the session's end was told");
    }

    for storage in storages {
        assert_eq!(
            Arc::strong_count(&storage),
            1,
            "the session let go of its storage"
        );
    }
}
