//! Joining a swarm by its info hashes: the torrent fetches the info
//! dictionary from a peer, byte for byte as the info hashes name it, and
//! no piece. The torrent's metadata is reported once even when
//! libtorrent's alert for it was lost, and the torrent is then paused; a
//! torrent added again by the same hashes is not.

use std::net::SocketAddr;
use std::sync::Arc;

use bw_adapter_torrent::session::{AddMagnet, Alert, Session, Settings, TorrentId};
use bw_core::ports::StoragePort;
use bw_core::torrent::{InfoHashes, Metainfo};
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::Version;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::support::session::{Side, Transfer, clock, manual_clock, tick, torrent, until, within_ticks};

/// Joins `info_hashes` with `peers`, discovery allowed.
fn magnet<'a>(
    info_hashes: InfoHashes,
    peers: &'a [SocketAddr],
    storage: Arc<dyn StoragePort>,
) -> AddMagnet<'a> {
    AddMagnet {
        info_hashes,
        peers,
        storage,
        is_discovery_allowed: true,
    }
}

/// Ticks a reported torrent is watched for a second report.
const WATCHED_TICKS: u32 = 30;

async fn fetches_the_info(version: Version) {
    let seeding = Side::new(torrent(version), "/seed", true).await;
    let seeder = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let joiner = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let storage: Arc<dyn StoragePort> = Arc::new(MemoryStorage::default());
    let named = seeding.torrent.info_hashes();

    let id = joiner
        .add_magnet(magnet(named, &peers, storage))
        .await
        .expect("joins");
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
    let ticker = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let mut ticks = 0;
    loop {
        let info = session.metadata(id).await.expect("asks");
        if !info.is_empty() {
            return info;
        }
        for alert in ticker.alerts().await {
            if alert == Alert::Tick {
                tick(&mut ticks, "metadata");
            }
        }
    }
}

#[tokio::test]
async fn a_magnet_whose_alert_was_lost_still_reports_its_metadata_once() {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let seeder = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    // One alert fills the queue, so with none read every later one of
    // ordinary priority is lost, the metadata's among them.
    let small = Settings {
        alert_queue_size: 1,
        ..Settings::loopback()
    };
    let joiner = Session::start(&small, clock()).await.expect("starts");
    seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let storage: Arc<dyn StoragePort> = Arc::new(MemoryStorage::default());
    let named = seeding.torrent.info_hashes();
    let id = joiner
        .add_magnet(magnet(named, &peers, storage))
        .await
        .expect("joins");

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

/// Whether a peer that connects to `port` for `info_hash` is answered
/// with a handshake, rather than let go.
async fn is_answered(port: u16, info_hash: [u8; 20]) -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect(address).await.expect("connects");
    let mut handshake = b"\x13BitTorrent protocol".to_vec();
    handshake.extend_from_slice(&[0; 8]);
    handshake.extend_from_slice(&info_hash);
    handshake.extend_from_slice(b"-XX0000-000000000000");
    stream.write_all(&handshake).await.expect("sends");
    let mut answer = [0; 68];
    stream.read_exact(&mut answer).await.is_ok()
}

#[tokio::test]
async fn a_magnet_whose_metadata_arrived_turns_peers_away() {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let seeder = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let joiner = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let storage: Arc<dyn StoragePort> = Arc::new(MemoryStorage::default());
    let named = seeding.torrent.info_hashes();
    let id = joiner
        .add_magnet(magnet(named, &peers, storage))
        .await
        .expect("joins");

    until(&joiner, "metadata", |alert| {
        (*alert == Alert::Metadata(id)).then_some(())
    })
    .await;
    let joined = joiner.listen_port().await.expect("listens");
    let v1 = named.v1().expect("a v1 hash");

    assert!(
        within_ticks("seeder's answer", is_answered(port, v1)).await,
        "a torrent that runs answers"
    );
    let is_joiner_answered = within_ticks("joiner's answer", is_answered(joined, v1)).await;
    assert!(!is_joiner_answered, "a paused torrent turns peers away");
    within_ticks("joiner end", joiner.shutdown()).await;
    within_ticks("seeder end", seeder.shutdown()).await;
}

#[tokio::test]
async fn a_torrent_added_again_by_a_removed_magnets_hashes_runs() {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let leeching = Side::new(torrent(Version::V1), "/leech", false).await;
    let transfer_clock = manual_clock();
    let seeder = Session::start(&Settings::loopback(), transfer_clock.clone())
        .await
        .expect("starts");
    let leecher = Session::start(&Settings::loopback(), transfer_clock.clone())
        .await
        .expect("starts");
    let seeded = seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let storage: Arc<dyn StoragePort> = Arc::new(MemoryStorage::default());
    let joined = leecher
        .add_magnet(magnet(seeding.torrent.info_hashes(), &peers, storage))
        .await
        .expect("joins");
    // Its storage opened with the metadata, and that signal waits, unread.
    metadata_unread(&leecher, joined).await;

    leecher.remove(joined).await.expect("left");
    let id = leeching.add(&leecher, &peers).await;

    let transfer = Transfer {
        seeder,
        leecher,
        seeding,
        leeching,
        id,
        seeded,
        clock: transfer_clock,
    };
    transfer.finish().await;
    transfer.end().await;
}
