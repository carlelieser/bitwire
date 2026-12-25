use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::request::RequestContext;

use crate::support::hosted::{Hosted, capped};

const FIRST: &str = "https://example.com/first/file.bin";
const SECOND: &str = "https://example.com/second/file.bin";
const THIRD: &str = "https://example.com/third/file.bin";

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

const BEHIND: &str = "https://example.org/behind/file.bin";
const AHEAD: &str = "https://example.org/ahead/file.bin";
const ELSEWHERE: &str = "https://example.net/elsewhere/file.bin";

/// The half-made connection counts as none, so the two jobs settle instead
/// of handing the host's place back and forth for ever.
#[tokio::test(start_paused = true)]
async fn a_place_held_while_waiting_for_the_other_cap_holds_back_no_job() {
    let hosted = Hosted::start(capped(1, 1)).await;
    hosted.add(BEHIND).await;
    let first_probe = hosted.held_of(BEHIND).await;
    hosted.add(AHEAD).await;
    hosted.settled().await;
    hosted.server.serve(first_probe.id);
    let second_probe = hosted.held_of(AHEAD).await;
    let engine = hosted.engine.clone();
    let input = Locator::parse(ELSEWHERE).expect("test URL");
    let elsewhere = tokio::spawn(async move { engine.probe(input, RequestContext::default()).await });
    hosted.settled().await;

    hosted.server.serve(second_probe.id);
    hosted.settled().await;

    let probe = hosted.held_of(ELSEWHERE).await;
    hosted.server.serve(probe.id);
    elsewhere
        .await
        .expect("the probe ends")
        .expect("the probe answers");
    let range = hosted.held("the first range", |held| !held.is_probe).await;
    assert_eq!(
        range.url, BEHIND,
        "the job first in line for the host sends first"
    );
}
