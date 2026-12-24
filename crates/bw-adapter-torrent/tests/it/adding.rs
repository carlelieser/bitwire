//! Adding a torrent: a second add of one torrent is refused and leaves the
//! first as it was, and an add its caller stopped waiting for leaves no
//! torrent behind to fetch or seed for no one.

use std::future::poll_fn;
use std::net::SocketAddr;
use std::task::Poll;

use bw_adapter_torrent::session::{Alert, Session, Settings};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, Transfer, clock, tick, torrent};

/// Ticks an abandoned add is watched for a piece; a torrent left behind
/// moves the whole test torrent in far fewer.
const WATCHED_TICKS: u32 = 30;

#[tokio::test]
async fn a_second_add_of_one_torrent_is_refused() {
    let transfer = Transfer::start(Version::V1, |_| {}).await;
    let again = Side::new(torrent(Version::V1), "/again", false).await;
    let storage = std::sync::Arc::clone(&again.watched);

    let added = transfer.leecher.add(again.request(&[])).await;

    assert!(added.is_err(), "the second add was refused");
    transfer.finish().await;
    transfer.end().await;
    assert_eq!(
        std::sync::Arc::strong_count(&storage),
        2,
        "only the test holds it"
    );
}

#[tokio::test]
async fn an_abandoned_add_leaves_no_torrent() {
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let leeching = Side::new(torrent(Version::V1), "/leech", false).await;
    let seeder = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let leecher = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    seeding.add(&seeder, &[]).await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];

    // Polled once, so the blocking add has started, then dropped.
    let mut add = Box::pin(leecher.add(leeching.request(&peers)));
    poll_fn(|context| {
        let _ = add.as_mut().poll(context);
        Poll::Ready(())
    })
    .await;
    drop(add);

    let mut ticks = 0;
    while ticks < WATCHED_TICKS {
        for alert in leecher.alerts().await {
            match alert {
                Alert::Tick => tick(&mut ticks, "watched add"),
                Alert::PieceFinished(_, piece) => panic!("piece {piece} came in for no one"),
                _ => {}
            }
        }
    }
    leecher.shutdown().await;
    seeder.shutdown().await;
}
