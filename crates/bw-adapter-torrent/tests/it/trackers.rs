//! libtorrent never announces to a tracker (ADR-0004, A-55): the core runs
//! every announce, so a torrent whose metainfo names trackers moves between
//! two sessions while those trackers receive nothing.

use bw_adapter_torrent::session::Alert;
use bw_core::torrent::Metainfo;
use bw_testkit::torrent::{TorrentBuilder, Version};
use tokio::net::{TcpListener, UdpSocket};

use crate::support::session::{PIECE, Side, Transfer, contents, tick};

/// Ticks the trackers are watched once the transfer is done.
const WATCHED_TICKS: u32 = 30;

#[tokio::test]
async fn libtorrent_announces_to_no_tracker() {
    let http = TcpListener::bind("127.0.0.1:0").await.expect("binds");
    let udp = UdpSocket::bind("127.0.0.1:0").await.expect("binds");
    let http_url = format!("http://{}/announce", http.local_addr().expect("bound"));
    let udp_url = format!("udp://{}/announce", udp.local_addr().expect("bound"));
    let [first, second] = contents();
    let bytes = TorrentBuilder::new("t", Version::Hybrid)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
        .tracker(&http_url)
        .tracker(&udp_url)
        .build();
    let torrent = Metainfo::parse(&bytes).expect("parses");
    let seeding = Side::new(torrent.clone(), "/seed", true).await;
    let leeching = Side::new(torrent, "/leech", false).await;
    let transfer = Transfer::join(
        seeding,
        leeching,
        &bw_adapter_torrent::session::Settings::loopback(),
    )
    .await;

    let mut datagram = [0; 64];
    let watched = async {
        transfer.finish().await;
        let mut ticks = 0;
        while ticks < WATCHED_TICKS {
            for alert in transfer.leecher.alerts().await {
                if alert == Alert::Tick {
                    tick(&mut ticks, "watch");
                }
            }
        }
    };
    tokio::select! {
        () = watched => {}
        _ = http.accept() => panic!("an HTTP tracker was reached"),
        _ = udp.recv_from(&mut datagram) => panic!("a UDP tracker was reached"),
    }
    transfer.end().await;
}
