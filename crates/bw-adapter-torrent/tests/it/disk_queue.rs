//! Back-pressure (ADR-0007 "The disk"): while a torrent's writes wait on
//! its storage, the bytes it takes from peers stop at libtorrent's
//! `max_queued_disk_bytes`, and flow again once the writes go on.

use std::time::Duration;

use bw_adapter_torrent::session::{Alert, Settings};

use crate::support::session::{PIECE, Side, Transfer, large_torrent, tick};

/// libtorrent's floor for the bytes written but not yet on disk.
const QUEUED: u32 = 16 * 1024;
/// The seeder's upload rate while the writes wait: unchecked, the leecher
/// would take about this much each tick's second.
const RATE: u64 = 256 * 1024;
/// Ticks the held download is watched, the clock moving a second at each.
const WATCHED_TICKS: u32 = 30;
/// What may come in while the writes wait: the queued bytes, the block
/// that crossed them, and what was already read from the connection.
const MOST: u64 = 8 * PIECE;

#[tokio::test]
async fn held_writes_stop_the_download_at_the_queued_bytes() {
    let (torrent, data) = large_torrent(64);
    let seeding = Side::holding(torrent.clone(), "/seed", Some(vec![data])).await;
    let leeching = Side::holding(torrent, "/leech", None).await;
    leeching.watched.hold();
    let settings = Settings {
        max_queued_disk_bytes: QUEUED,
        ..Settings::loopback()
    };
    let transfer = Transfer::join(seeding, leeching, &settings).await;
    transfer.seeder.set_rates(transfer.seeded, None, Some(RATE));

    let mut ticks = 0;
    let mut downloaded = 0;
    while ticks < WATCHED_TICKS {
        for alert in transfer.leecher.alerts().await {
            match alert {
                Alert::Tick => {
                    tick(&mut ticks, "watch");
                    transfer.clock.advance(Duration::from_secs(1));
                }
                Alert::Stats(id, stats) if id == transfer.id => downloaded = stats.downloaded,
                _ => {}
            }
        }
    }

    assert_eq!(transfer.leeching.watched.waiting(), 1, "a write waits");
    assert!(downloaded <= MOST, "{downloaded} bytes came in");
    transfer.seeder.set_rates(transfer.seeded, None, None);
    transfer.leeching.watched.release();
    transfer.finish().await;
    transfer.end().await;
}
