//! A download under a speed limit is checked as one without: the digests
//! a response gives reach the check through the stream the limit paces
//! (ARCHITECTURE §7.6).

mod support;

use std::sync::Arc;

use bw_core::job::State;
use bw_testkit::fakes::{FNV1A_32, FNV1A_64};
use support::served::{Fixture, Served, Setup, UNIT, body, checksum, fnv};

#[tokio::test(start_paused = true)]
async fn a_range_failing_its_content_digest_under_a_limit_is_fetched_again() {
    let whole = fnv(&body(4 * UNIT)).await;
    let protocol = Arc::new(Served {
        content_digest: Some(FNV1A_32.clone()),
        ..Served::new(body(4 * UNIT), vec![checksum(FNV1A_64.clone(), whole)])
    });
    protocol.wrong_content_at.lock().expect("wrong").push(0);
    let setup = Setup {
        connections: 2,
        download_limit: Some(1_000_000),
        ..Setup::new(protocol.clone())
    };
    let fixture = Fixture::start(setup).await;

    let id = fixture.add().await;
    let done = fixture.settled(id).await;

    assert_eq!(done.state, State::Complete, "{:?}", protocol.opens());
    let again = protocol.opens().iter().filter(|start| **start == 0).count();
    assert_eq!(again, 2, "the failed range, then once more");
}
