//! Which peers a session reaches (FEATURES F-2.10 "Peer addresses"): one
//! that allows only public peers refuses a peer on loopback, written as
//! IPv4 or as IPv4-mapped IPv6, until the torrent allows local peers, and
//! one at an address for documentation, benchmarking, or local use; no
//! session dials a privileged port.

use std::net::SocketAddr;

use bw_adapter_torrent::session::{Alert, Session, Settings, TorrentId};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, Transfer, clock, manual_clock, torrent, until};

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
async fn swarm(settings: &Settings) -> (Transfer, SocketAddr) {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let leeching = Side::new(torrent(Version::V1), "/leech", false).await;
    let clock = manual_clock();
    let seeder = Session::start(&Settings::loopback(), clock.clone())
        .await
        .expect("starts");
    let leecher = Session::start(settings, clock.clone()).await.expect("starts");
    let seeded = seeding.add(&seeder, &[]).await;
    let id = leeching.add(&leecher, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let transfer = Transfer {
        seeder,
        leecher,
        seeding,
        leeching,
        id,
        seeded,
        clock,
    };
    (transfer, SocketAddr::from(([127, 0, 0, 1], port)))
}

#[tokio::test]
async fn a_public_session_refuses_a_loopback_peer() {
    let (transfer, address) = swarm(&public_only()).await;

    transfer.leecher.add_peers(transfer.id, &[address]);

    blocked(&transfer.leecher, transfer.id).await;
    transfer.end().await;
}

#[tokio::test]
async fn a_public_session_refuses_a_loopback_peer_written_as_ipv6() {
    let (transfer, address) = swarm(&public_only()).await;
    let SocketAddr::V4(v4) = address else {
        panic!("the seeder listens on IPv4")
    };
    let mapped = SocketAddr::from((v4.ip().to_ipv6_mapped(), v4.port()));

    transfer.leecher.add_peers(transfer.id, &[mapped]);

    blocked(&transfer.leecher, transfer.id).await;
    transfer.end().await;
}

#[tokio::test]
async fn a_torrent_that_allows_local_peers_reaches_one() {
    let (transfer, address) = swarm(&public_only()).await;

    transfer.leecher.set_local_peers(transfer.id, true);
    transfer.leecher.add_peers(transfer.id, &[address]);

    transfer.finish().await;
    transfer.end().await;
}

#[tokio::test]
async fn no_session_dials_a_privileged_port() {
    let (transfer, _) = swarm(&Settings::loopback()).await;

    transfer
        .leecher
        .add_peers(transfer.id, &[SocketAddr::from(([127, 0, 0, 1], 80))]);

    blocked(&transfer.leecher, transfer.id).await;
    transfer.end().await;
}

/// A session that allows only public peers refuses a peer at `address`.
async fn refuses(address: &str) {
    let leeching = Side::new(torrent(Version::V1), "/leech", false).await;
    let session = Session::start(&public_only(), clock()).await.expect("starts");
    let id = leeching.add(&session, &[]).await;
    let peer: SocketAddr = address.parse().expect("an address");

    session.add_peers(id, &[peer]);

    blocked(&session, id).await;
    session.shutdown().await;
}

#[tokio::test]
async fn a_documentation_address_is_refused() {
    for address in [
        "192.0.2.7:6881",
        "198.51.100.7:6881",
        "203.0.113.7:6881",
        "[2001:db8::7]:6881",
    ] {
        refuses(address).await;
    }
}

#[tokio::test]
async fn a_benchmarking_address_is_refused() {
    refuses("198.19.0.7:6881").await;
}

#[tokio::test]
async fn a_site_local_address_is_refused() {
    refuses("[fec0::7]:6881").await;
}

#[tokio::test]
async fn an_ipv4_compatible_address_is_refused() {
    refuses("[::7f00:1]:6881").await;
}

#[tokio::test]
async fn a_local_nat64_address_is_refused() {
    refuses("[64:ff9b:1::7f00:1]:6881").await;
}
