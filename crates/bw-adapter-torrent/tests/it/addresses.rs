//! Which peers a session reaches (FEATURES F-2.10 "Peer addresses"): one
//! that allows only public peers refuses a peer on loopback, written as
//! IPv4 or as IPv4-mapped IPv6, until the torrent allows local peers, and
//! no session dials a privileged port.

use std::net::SocketAddr;

use bw_adapter_torrent::session::{Alert, Session, Settings, TorrentId};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, Transfer, torrent, until};

/// Public peers only, on loopback so the test stays on this machine.
fn public_only() -> Settings {
    Settings {
        is_local_peers: false,
        ..Settings::loopback()
    }
}

/// Waits for `id`'s next refused peer, failing on a finished piece first.
async fn blocked(session: &Session, id: TorrentId) {
    until(session, "blocked peer", |alert| match alert {
        Alert::PeerBlocked(torrent) if *torrent == id => Some(()),
        Alert::PieceFinished(torrent, piece) if *torrent == id => panic!("piece {piece} came in"),
        _ => None,
    })
    .await;
}

/// A seeder, and a leecher started with `settings` that has the torrent
/// with no peer yet; the seeder's address.
async fn swarm(settings: &Settings) -> (Session, Session, Side, Side, TorrentId, SocketAddr) {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let leeching = Side::new(torrent(Version::V1), "/leech", false).await;
    let seeder = Session::start(&Settings::loopback()).await.expect("starts");
    let leecher = Session::start(settings).await.expect("starts");
    seeding.add(&seeder, &[]).await;
    let id = leeching.add(&leecher, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    (
        seeder,
        leecher,
        seeding,
        leeching,
        id,
        SocketAddr::from(([127, 0, 0, 1], port)),
    )
}

#[tokio::test]
async fn a_public_session_refuses_a_loopback_peer() {
    let (seeder, leecher, _seeding, _leeching, id, address) = swarm(&public_only()).await;

    leecher.add_peers(id, &[address]);

    blocked(&leecher, id).await;
    leecher.shutdown().await;
    seeder.shutdown().await;
}

#[tokio::test]
async fn a_public_session_refuses_a_loopback_peer_written_as_ipv6() {
    let (seeder, leecher, _seeding, _leeching, id, address) = swarm(&public_only()).await;
    let SocketAddr::V4(v4) = address else {
        panic!("the seeder listens on IPv4")
    };
    let mapped = SocketAddr::from((v4.ip().to_ipv6_mapped(), v4.port()));

    leecher.add_peers(id, &[mapped]);

    blocked(&leecher, id).await;
    leecher.shutdown().await;
    seeder.shutdown().await;
}

#[tokio::test]
async fn a_torrent_that_allows_local_peers_reaches_one() {
    let (seeder, leecher, seeding, leeching, id, address) = swarm(&public_only()).await;

    leecher.set_local_peers(id, true);
    leecher.add_peers(id, &[address]);

    let transfer = Transfer {
        seeder,
        leecher,
        seeding,
        leeching,
        id,
    };
    transfer.finish().await;
    transfer.end().await;
}

#[tokio::test]
async fn no_session_dials_a_privileged_port() {
    let (seeder, leecher, _seeding, _leeching, id, _) = swarm(&Settings::loopback()).await;

    leecher.add_peers(id, &[SocketAddr::from(([127, 0, 0, 1], 80))]);

    blocked(&leecher, id).await;
    leecher.shutdown().await;
    seeder.shutdown().await;
}
