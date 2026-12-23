//! Joining a swarm by its info hashes: the torrent fetches the info
//! dictionary from a peer, byte for byte as the info hashes name it, and
//! no piece.

use std::net::SocketAddr;
use std::sync::Arc;

use bw_adapter_torrent::session::{Alert, Session, Settings};
use bw_core::ports::StoragePort;
use bw_core::torrent::Metainfo;
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::Version;

use crate::support::session::{Side, tick, torrent, within_ticks};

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
