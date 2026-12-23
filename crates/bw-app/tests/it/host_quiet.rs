//! A `Retry-After` reply holds back every job's new requests to that host,
//! probes included, until it is over (FEATURES F-2.3). Time is paused, so
//! it moves only when every task waits and a request a job may send is
//! sent before the clock passes it.

mod support;

use std::sync::Arc;
use std::time::Duration;

use bw_app::Data;
use bw_core::job::{PauseReason, State};
use bw_core::ports::{ClockPort, JobRecord};
use bw_core::time::Timestamp;
use support::quiet_host::{
    CHUNK, GATE, OTHER_HOST, SAME_HOST, add, at, busy_for, complete, failure, requests_to, reset,
    sent_between, start, start_on, start_with_clock,
};
use support::{BLOCK, GatedProtocol, PausedClock, URL};
use tokio::time::Instant;

/// The running job's first stream stalls, so it keeps one connection open
/// throughout; its other one fails once the gate opens.
#[tokio::test(start_paused = true)]
async fn a_running_job_opens_nothing_on_the_host_until_another_jobs_retry_after_is_over() {
    let (fixture, breaking) = start_on(GatedProtocol::gated_at(GATE).stalling_first_at(0)).await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    breaking.break_streams_of(SAME_HOST, at(GATE + CHUNK, reset()));
    add(&fixture, SAME_HOST).await;
    fixture
        .until("the running job opened its ranges", || {
            requests_to(&breaking, SAME_HOST).len() >= 3
        })
        .await;

    let busy = add(&fixture, URL).await;
    let replied = failure(&fixture, &breaking, 1).await;
    fixture.protocol.release();
    let over = replied + Duration::from_secs(30);
    tokio::time::sleep_until(over).await;
    fixture
        .until("the running job reopened its range", || {
            let mut requests = requests_to(&breaking, SAME_HOST).into_iter();
            requests.any(|request| request.at >= over)
        })
        .await;
    fixture.wait_for_state(busy, State::Complete).await;

    let early = sent_between(&breaking, replied, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
    let stalled = fixture.protocol.live(SAME_HOST);
    assert!(stalled >= 1, "the running connection stayed open");
}

#[tokio::test(start_paused = true)]
async fn a_job_added_to_the_quiet_host_waits_to_probe() {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    let busy = add(&fixture, URL).await;
    let replied = failure(&fixture, &breaking, 1).await;

    let added = add(&fixture, SAME_HOST).await;
    fixture.protocol.release();
    let over = replied + Duration::from_secs(30);
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy, added]).await;

    let early = sent_between(&breaking, replied, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
    let probes = requests_to(&breaking, SAME_HOST)
        .into_iter()
        .filter(|request| request.is_probe);
    assert!(probes.clone().count() > 0, "the added job probed");
    assert!(probes.into_iter().all(|probe| probe.at >= over));
}

#[tokio::test(start_paused = true)]
async fn a_retry_after_on_a_probe_quiets_the_host() {
    let (fixture, breaking) = start().await;
    breaking.fail_next_probe_of(URL, busy_for(30));
    fixture.protocol.release();
    let busy = add(&fixture, URL).await;
    let replied = failure(&fixture, &breaking, 1).await;

    let added = add(&fixture, SAME_HOST).await;
    let over = replied + Duration::from_secs(30);
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy, added]).await;

    let early = sent_between(&breaking, replied, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
}

#[tokio::test(start_paused = true)]
async fn another_host_is_not_held_back() {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    let busy = add(&fixture, URL).await;
    let replied = failure(&fixture, &breaking, 1).await;

    let other = add(&fixture, OTHER_HOST).await;
    fixture.protocol.release();
    fixture.wait_for_state(other, State::Complete).await;

    let over = replied + Duration::from_secs(30);
    let requests = requests_to(&breaking, OTHER_HOST);
    assert!(requests.len() >= 2, "it probed and opened: {requests:?}");
    assert!(requests.iter().all(|request| request.at < over), "{requests:?}");
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy]).await;
}

/// A second reply `later` seconds after the first, asking for `seconds`,
/// ends the quiet period at the later of the two ends.
async fn holds_until_the_later_end(later: u64, seconds: u64) {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    breaking.break_streams_of(URL, at(GATE + CHUNK, busy_for(seconds)));
    let busy = add(&fixture, URL).await;
    let first = failure(&fixture, &breaking, 1).await;
    tokio::time::sleep_until(first + Duration::from_secs(later)).await;
    fixture.protocol.release();
    let second = failure(&fixture, &breaking, 2).await;

    let added = add(&fixture, SAME_HOST).await;
    let over = (first + Duration::from_secs(30)).max(second + Duration::from_secs(seconds));
    tokio::time::sleep_until(over).await;
    complete(&fixture, &[busy, added]).await;

    let early = sent_between(&breaking, first, over);
    assert!(early.is_empty(), "requests during the quiet period: {early:?}");
}

#[tokio::test(start_paused = true)]
async fn a_longer_retry_after_extends_the_quiet_period() {
    holds_until_the_later_end(10, 60).await;
}

#[tokio::test(start_paused = true)]
async fn a_shorter_retry_after_never_shortens_it() {
    holds_until_the_later_end(10, 5).await;
}

fn is_paused(job: &JobRecord) -> bool {
    matches!(
        job.state,
        State::Paused {
            reason: PauseReason::User,
            ..
        }
    )
}

/// How a job is stopped while it waits to probe.
#[derive(Clone, Copy, Debug)]
enum Ending {
    Pause,
    Removal,
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_out_the_quiet_period_stops_cleanly() {
    for ending in [Ending::Pause, Ending::Removal] {
        let (fixture, breaking) = start().await;
        breaking.break_streams_of(URL, at(BLOCK, busy_for(3600)));
        add(&fixture, URL).await;
        let replied = failure(&fixture, &breaking, 1).await;
        let waiting = add(&fixture, SAME_HOST).await;
        fixture.wait_for_state(waiting, State::Waiting).await;

        if let Ending::Pause = ending {
            fixture.engine.pause(waiting).await.expect("pause");
            fixture.wait_for(waiting, is_paused).await;
        }
        // Removal waits for the job's task to end, so it returns only once
        // the job stopped waiting.
        let engine = &fixture.engine;
        engine.remove(waiting, Data::KeepFinished).await.expect("remove");
        let quiet_end = replied + Duration::from_secs(3600);
        assert!(Instant::now() < quiet_end, "{ending:?}: the job stopped at once");
        assert!(engine.job(waiting).await.is_err(), "the job is gone");
        tokio::time::sleep_until(replied + Duration::from_secs(3601)).await;
        let sent = requests_to(&breaking, SAME_HOST);
        assert!(sent.is_empty(), "{ending:?}: {sent:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_job_waiting_for_the_host_says_when_the_quiet_period_ends() {
    let clock = Arc::new(PausedClock::default());
    let (fixture, breaking) = start_with_clock(GatedProtocol::gated_at(GATE), clock.clone()).await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    let busy = add(&fixture, URL).await;
    let replied_at = failure(&fixture, &breaking, 1).await;
    let replied = clock.wall().0;

    let added = add(&fixture, SAME_HOST).await;
    let waiting = fixture.wait_for_state(added, State::Waiting).await;
    fixture.protocol.release();
    tokio::time::sleep_until(replied_at + Duration::from_secs(31)).await;
    let done = fixture.wait_for_state(added, State::Complete).await;
    complete(&fixture, &[busy]).await;

    let retry_at = waiting.retry_at.expect("a waiting job says when it retries").0;
    assert!(
        (replied + 29..=replied + 31).contains(&retry_at),
        "{retry_at} after {replied}"
    );
    assert_eq!(done.retry_at, None);
}

#[tokio::test(start_paused = true)]
async fn a_longer_retry_after_moves_the_time_a_waiting_job_reports() {
    let (fixture, breaking) = start().await;
    breaking.break_streams_of(URL, at(BLOCK, busy_for(30)));
    breaking.break_streams_of(URL, at(GATE + CHUNK, busy_for(120)));
    let busy = add(&fixture, URL).await;
    let first = failure(&fixture, &breaking, 1).await;
    let added = add(&fixture, SAME_HOST).await;
    let before = fixture
        .wait_for_state(added, State::Waiting)
        .await
        .retry_at
        .expect("time")
        .0;

    tokio::time::sleep_until(first + Duration::from_secs(10)).await;
    fixture.protocol.release();
    failure(&fixture, &breaking, 2).await;
    tokio::time::sleep_until(first + Duration::from_secs(31)).await;
    let after = fixture
        .wait_for(added, |job| job.retry_at > Some(Timestamp(before + 60)))
        .await;

    assert_eq!(after.state, State::Waiting);
    tokio::time::sleep_until(first + Duration::from_secs(140)).await;
    complete(&fixture, &[busy, added]).await;
}
