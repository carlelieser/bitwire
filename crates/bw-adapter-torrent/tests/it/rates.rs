//! A torrent's rates and selection while it runs: a rate of zero moves no
//! piece in that direction until it is lifted, a stopped upload holds only
//! so many reads, and a skipped file is fetched once it is selected.

use std::net::SocketAddr;

use bw_adapter_torrent::session::{Alert, Session, Settings, TorrentId};
use bw_core::torrent::{FilePriority, PieceSet};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, clock, tick, torrent, within_ticks};

/// Ticks a stopped direction is watched; the whole test torrent moves in
/// far fewer.
const WATCHED_TICKS: u32 = 30;

/// A seeder and a leecher not yet given the seeder's address.
struct Pair {
    seeder: Session,
    leecher: Session,
    seeded: TorrentId,
    id: TorrentId,
    peer: SocketAddr,
    _sides: (Side, Side),
}

impl Pair {
    async fn start(seeder: &Settings, priorities: &[FilePriority]) -> Self {
        let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
        let mut leeching = Side::new(torrent(Version::V1), "/leech", false).await;
        leeching.priorities = priorities.to_vec();
        let seeder = Session::start(seeder, clock()).await.expect("starts");
        let leecher = Session::start(&Settings::loopback(), clock())
            .await
            .expect("starts");
        let seeded = seeding.add(&seeder, &[]).await;
        let id = leeching.add(&leecher, &[]).await;
        let port = seeder.listen_port().await.expect("listens");
        let peer = SocketAddr::from(([127, 0, 0, 1], port));
        let _sides = (seeding, leeching);
        Self {
            seeder,
            leecher,
            seeded,
            id,
            peer,
            _sides,
        }
    }

    fn connect(&self) {
        self.leecher.add_peers(self.id, &[self.peer]);
    }

    /// Fails the test if a piece of `pieces` finishes in the leecher within
    /// [`WATCHED_TICKS`]; `each_tick` runs on every tick.
    async fn watch(&self, pieces: &[u32], mut each_tick: impl FnMut()) {
        let mut ticks = 0;
        while ticks < WATCHED_TICKS {
            for alert in self.leecher.alerts().await {
                match alert {
                    Alert::Tick => {
                        tick(&mut ticks, "watch");
                        each_tick();
                    }
                    Alert::PieceFinished(_, piece) if pieces.contains(&piece) => {
                        panic!("piece {piece} moved")
                    }
                    _ => {}
                }
            }
        }
    }

    /// Waits until every piece of `pieces` has finished in the leecher.
    async fn finish(&self, pieces: &[u32]) {
        let mut finished = PieceSet::empty(4);
        let mut ticks = 0;
        while pieces.iter().any(|piece| !finished.contains(*piece)) {
            for alert in self.leecher.alerts().await {
                match alert {
                    Alert::PieceFinished(_, piece) => _ = finished.insert(piece),
                    Alert::Tick => tick(&mut ticks, "pieces"),
                    _ => {}
                }
            }
        }
    }

    async fn end(self) {
        within_ticks("leecher end", self.leecher.shutdown()).await;
        within_ticks("seeder end", self.seeder.shutdown()).await;
    }
}

const ALL: [u32; 4] = [0, 1, 2, 3];

#[tokio::test]
async fn a_stopped_upload_sends_no_piece_until_lifted() {
    let pair = Pair::start(&Settings::loopback(), &[]).await;
    pair.seeder.set_rates(pair.seeded, None, Some(0));
    pair.connect();

    pair.watch(&ALL, || {}).await;
    pair.seeder.set_rates(pair.seeded, None, None);

    pair.finish(&ALL).await;
    pair.end().await;
}

#[tokio::test]
async fn a_stopped_download_fetches_no_piece_until_lifted() {
    let pair = Pair::start(&Settings::loopback(), &[]).await;
    pair.leecher.set_rates(pair.id, Some(0), None);
    pair.connect();

    pair.watch(&ALL, || {}).await;
    pair.leecher.set_rates(pair.id, None, None);

    pair.finish(&ALL).await;
    pair.end().await;
}

#[tokio::test]
async fn a_stopped_upload_holds_no_more_reads_than_its_limit() {
    let settings = Settings {
        max_held_reads: 1,
        ..Settings::loopback()
    };
    let pair = Pair::start(&settings, &[]).await;
    pair.seeder.set_rates(pair.seeded, None, Some(0));
    // Each leecher asks for a block at least, so three ask for more than
    // the one read the seeder may hold.
    let mut others = Vec::new();
    for folder in ["/second", "/third"] {
        let side = Side::new(torrent(Version::V1), folder, false).await;
        let session = Session::start(&Settings::loopback(), clock())
            .await
            .expect("starts");
        side.add(&session, &[pair.peer]).await;
        others.push((session, side));
    }
    pair.connect();

    let mut most = 0;
    pair.watch(&ALL, || most = most.max(pair.seeder.held_reads(pair.seeded)))
        .await;

    assert_eq!(most, 1, "one read was held, and the rest refused");
    let failure = pair.seeder.storage_failure(pair.seeded);
    assert_eq!(failure, None, "a refused read is no storage failure");
    for (session, _) in others {
        within_ticks("leecher end", session.shutdown()).await;
    }
    // The seeder ends with a read still held.
    pair.end().await;
}

#[tokio::test]
async fn a_skipped_file_is_fetched_once_selected() {
    let skipped = [FilePriority::Normal, FilePriority::Skip];
    let pair = Pair::start(&Settings::loopback(), &skipped).await;
    pair.connect();

    // Pieces 0 to 2 hold bytes of the first file; piece 3 only the second's.
    pair.finish(&[0, 1, 2]).await;
    pair.watch(&[3], || {}).await;
    let metainfo = torrent(Version::V1);
    pair.leecher
        .set_priorities(pair.id, &metainfo, &[FilePriority::Normal; 2]);

    pair.finish(&[3]).await;
    pair.end().await;
}
