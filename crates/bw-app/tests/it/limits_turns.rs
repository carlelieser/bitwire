//! F-2.4: a job's connections share its limit evenly by bytes, whatever
//! their chunk sizes, and none is replaced or raced because the limit held
//! it back.

mod support;

use bw_app::{Settings, Tuning};
use support::flowing::Flowing;
use support::limited::{Limited, settings};

const A: &str = "https://example.com/a.bin";
const BLOCK: u64 = 64 * 1024;
/// A piece at the limit below.
const PIECE: u64 = 8_192;
const LIMIT: u64 = 4 * PIECE;

fn quarters() -> Vec<std::ops::Range<u64>> {
    (0..4)
        .map(|quarter| quarter * 4 * BLOCK..(quarter + 1) * 4 * BLOCK)
        .collect()
}

#[tokio::test(start_paused = true)]
async fn connections_with_small_and_large_chunks_share_the_limit_evenly() {
    let protocol = Flowing::default()
        .serving(A, 16 * BLOCK)
        .sending_chunks_of(&[1_024, 16_384, 16_384, 16_384]);
    let fixture = Limited::start(protocol, settings(4)).await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");

    let id = fixture.add(A, None).await;
    fixture.delivered(8 * BLOCK).await;
    let shown = fixture.engine.connections(id).await.expect("connections");
    let left: Vec<u64> = shown
        .connections
        .iter()
        .map(|connection| connection.remaining.end - connection.remaining.start)
        .collect();
    let spread = left.iter().max().expect("connections") - left.iter().min().expect("connections");
    assert!(
        spread <= PIECE,
        "halfway, each is within a piece of the others: {left:?}"
    );
    fixture.completed(id, A).await;

    assert_eq!(
        fixture.protocol.opens(A),
        quarters(),
        "no connection was replaced as slow, and none took over another's range"
    );
}

#[tokio::test(start_paused = true)]
async fn the_endgame_races_no_connection_the_limit_holds_back() {
    let racing = Settings {
        tuning: Tuning::default(),
        ..settings(4)
    };
    let fixture = Limited::start(Flowing::default().serving(A, 16 * BLOCK), racing).await;
    fixture
        .engine
        .set_download_limit(Some(LIMIT))
        .await
        .expect("limit");

    let id = fixture.add(A, None).await;
    fixture.completed(id, A).await;

    assert_eq!(fixture.protocol.opens(A), quarters(), "no range was raced");
    assert_eq!(
        *fixture.protocol.delivered().borrow(),
        16 * BLOCK,
        "no byte was fetched twice"
    );
}
