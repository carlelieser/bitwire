//! Joining a swarm by its info hashes: the torrent fetches the info
//! dictionary from a peer, byte for byte as the info hashes name it, and
//! no piece. The torrent's metadata is reported once even when
//! libtorrent's alert for it was lost.

use std::net::SocketAddr;
use std::sync::Arc;

use bw_adapter_torrent::session::{Alert, Session, Settings, TorrentId};
use bw_core::ports::StoragePort;
use bw_core::torrent::Metainfo;
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::Version;

use crate::support::session::{Side, tick, torrent, within_ticks};

/// Ticks a reported torrent is watched for a second report.
const WATCHED_TICKS: u32 = 30;

async fn fetches_the_info(version: Version) {
    let seeding = Side::new(torrent(version), "/seed", true).await;
    let seeder = Session::start(&Settings::loopback()).await.expect("starts");
    let joiner = Session::start(&Settings::loopback()).await.expect("starts");
    seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let storage: Arc<dyn StoragePort> = Arc::new(MemoryStorage::default());
    let named = seeding.torrent.info_hashes();

    let id = joiner.add_magnet(named, &peers, storage).await.expect("joins");
    let mut ticks = 0;
    let mut has_metadata = false;
    while !has_metadata {
        for alert in joiner.alerts().await {
            match alert {
                Alert::Metadata(torrent) => has_metadata |= torrent == id,
                Alert::PieceFinished(_, piece) => panic!("piece {piece} was fetched"),
                Alert::Tick => tick(&mut ticks, "metadata"),
                _ => {}
            }
        }
    }
    let info = joiner.metadata(id).await.expect("has it");

    assert_eq!(&info[..], &seeding.torrent.info_bytes()[..]);
    let fetched = Metainfo::from_fetched_info(&info, &named).expect("checks");
    assert_eq!(fetched.info_hashes(), named);
    within_ticks("joiner end", joiner.shutdown()).await;
    within_ticks("seeder end", seeder.shutdown()).await;
}

#[tokio::test]
async fn a_v1_magnet_fetches_the_info_dictionary() {
    fetches_the_info(Version::V1).await;
}

#[tokio::test]
async fn a_v2_magnet_fetches_the_info_dictionary() {
    fetches_the_info(Version::V2).await;
}

#[tokio::test]
async fn a_hybrid_magnet_fetches_the_info_dictionary() {
    fetches_the_info(Version::Hybrid).await;
}

/// Waits, reading no alert of `session`, until it has `id`'s info
/// dictionary; ticks of a session of its own bound the wait.
async fn metadata_unread(session: &Session, id: TorrentId) -> Vec<u8> {
    let clock = Session::start(&Settings::loopback()).await.expect("starts");
    let mut ticks = 0;
    loop {
        let info = session.metadata(id).await.expect("asks");
        if !info.is_empty() {
            return info;
        }
        for alert in clock.alerts().await {
            if alert == Alert::Tick {
                tick(&mut ticks, "metadata");
            }
        }
    }
}

#[tokio::test]
async fn a_magnet_whose_alert_was_lost_still_reports_its_metadata_once() {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let seeder = Session::start(&Settings::loopback()).await.expect("starts");
    // One alert fills the queue, so with none read every later one of
    // ordinary priority is lost, the metadata's among them.
    let small = Settings {
        alert_queue_size: 1,
        ..Settings::loopback()
    };
    let joiner = Session::start(&small).await.expect("starts");
    seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let storage: Arc<dyn StoragePort> = Arc::new(MemoryStorage::default());
    let named = seeding.torrent.info_hashes();
    let id = joiner.add_magnet(named, &peers, storage).await.expect("joins");

    let info = metadata_unread(&joiner, id).await;
    let mut reports = 0;
    let (mut waited, mut watched) = (0, 0);
    while watched < WATCHED_TICKS {
        for alert in joiner.alerts().await {
            match alert {
                Alert::Metadata(torrent) if torrent == id => reports += 1,
                Alert::Tick if reports > 0 => watched += 1,
                Alert::Tick => tick(&mut waited, "metadata report"),
                _ => {}
            }
        }
    }

    assert_eq!(reports, 1, "reported once");
    assert_eq!(&info[..], &seeding.torrent.info_bytes()[..]);
    within_ticks("joiner end", joiner.shutdown()).await;
    within_ticks("seeder end", seeder.shutdown()).await;
}
