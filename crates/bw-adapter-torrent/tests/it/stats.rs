//! Each torrent's `Stats` comes once a second on the clock the session was
//! given (A-43 C3, A-58 Q4), repeated for a torrent whose counts do not
//! change, and never while that clock stands.

use std::time::Duration;

use bw_adapter_torrent::session::{Alert, Session, Settings, TorrentId};
use bw_testkit::torrent::Version;

use crate::support::session::{Side, manual_clock, tick, torrent};

/// Ticks each second is watched: three seconds of the session's own ticks,
/// in which a repeat on another clock would come.
const WATCHED_TICKS: u32 = 30;

/// How many `Stats` of `id` come within [`WATCHED_TICKS`].
async fn stats_of(session: &Session, id: TorrentId) -> u32 {
    let (mut ticks, mut count) = (0, 0);
    while ticks < WATCHED_TICKS {
        for alert in session.alerts().await {
            match alert {
                Alert::Tick => tick(&mut ticks, "watch"),
                Alert::Stats(torrent, _) if torrent == id => count += 1,
                _ => {}
            }
        }
    }
    count
}

#[tokio::test]
async fn an_unchanging_torrent_reports_its_stats_once_a_second_on_the_clock() {
    let clock = manual_clock();
    let seeding = Side::new(torrent(Version::V1), "/seed", true).await;
    let session = Session::start(&Settings::loopback(), clock.clone())
        .await
        .expect("starts");
    let id = seeding.add(&session, &[]).await;

    assert_eq!(stats_of(&session, id).await, 0, "none while the clock stands");
    for second in 1..=3 {
        clock.advance(Duration::from_secs(1));
        assert_eq!(stats_of(&session, id).await, 1, "second {second}");
    }
    session.shutdown().await;
}
