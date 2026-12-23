//! F-2.1 acceptance: against a server that caps each connection at 1 MB/s,
//! N connections download at no less than 0.9 × N MB/s, and never more than
//! N requests run at once. The server paces each connection on a manual
//! clock the test moves only once the bytes sent have reached the engine,
//! so the speed is the same on any runner (`support::capped`).

use crate::support::capped::{Capped, PATH, RATE, folder};

async fn reaches_nine_tenths_of_the_caps(connections: usize) {
    let capped = Capped::start(connections).await;

    let job = capped.add().await;
    let speed = capped.measure(job).await;

    let floor = 9 * connections as u64 * RATE / 10;
    assert!(
        speed >= floor,
        "{speed} B/s is under 0.9 × {connections} × {RATE} B/s"
    );
    let in_flight = capped.server.connections().peak_in_flight;
    assert!(
        in_flight <= connections as u64,
        "{in_flight} requests ran at once"
    );
    let written = capped.storage.file(&folder().join(&PATH[1..]));
    assert!(written == Some(capped.data), "the file differs from the source");
}

#[tokio::test]
async fn four_capped_connections_reach_nine_tenths_of_four_times_the_cap() {
    reaches_nine_tenths_of_the_caps(4).await;
}

#[tokio::test]
async fn eight_capped_connections_reach_nine_tenths_of_eight_times_the_cap() {
    reaches_nine_tenths_of_the_caps(8).await;
}
