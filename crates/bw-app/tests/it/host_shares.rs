//! FEATURES F-2.1: while a job that wants a connection holds none on a
//! host, no other job takes more there, so the next connection to come
//! free on the host, at the next end of a range, is the job's.

use bw_core::job::State;

use crate::support::hosted::{Hosted, capped};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";
const THIRD: &str = "https://example.com/third/file.bin";

/// Two downloads hold the host's four connections, two each, with no
/// speed limit. A third job's probe takes the first range's place as it
/// ends; once the probe returns, the third job's first range takes the
/// probe's place, though the first job waited for one before it did.
#[tokio::test(start_paused = true)]
async fn a_job_holding_no_connection_takes_the_next_to_come_free() {
    let hosted = Hosted::start(capped(4, 64)).await;
    let (_, ending) = hosted.downloading(FIRST).await;
    hosted
        .held("the first job's second range", |held| {
            held.url == FIRST && held.id != ending.id
        })
        .await;
    let (_, second) = hosted.downloading(SECOND).await;
    hosted
        .held("the second job's second range", |held| {
            held.url == SECOND && held.id != second.id
        })
        .await;
    let third = hosted.add(THIRD).await;
    hosted
        .wait_for_state(third, |state| *state == State::Starting)
        .await;

    hosted.server.serve(ending.id);
    let probe = hosted.held_of(THIRD).await;
    hosted.server.serve(probe.id);

    let range = hosted
        .held("the third job's first range", |held| held.url == THIRD)
        .await;
    let since_probe = hosted
        .server
        .arrived()
        .into_iter()
        .skip_while(|held| held.id != probe.id);
    let ids: Vec<u64> = since_probe.map(|held| held.id).collect();
    assert_eq!(ids, [probe.id, range.id], "another job sent first");
}
