//! `history.retention` (FEATURES F-3.4): finished jobs leave the history
//! once the policy has run out for them.

use crate::support;

use std::time::Duration;

use bw_core::job::{Failure, JobErrorKind, PauseReason, State, StepIndex};
use bw_core::ports::{DomainEvent, JobMatch, JobOrder, JobQuery, SealedContext, StatePort, StateWrite};
use bw_core::retention::Retention;
use bw_core::search::SearchText;
use support::history::{DAY, EVERY, History, PAUSE, START};

#[tokio::test(start_paused = true)]
async fn a_job_is_kept_until_its_days_have_passed_and_then_removed() {
    let history = History::start(Retention::Days(30), 100).await;
    let near = history.complete(29).await;
    let past = history.complete(31).await;

    history.pass_after(EVERY).await;

    assert!(history.is_listed(near).await, "29 days and a pass is within 30");
    assert!(!history.is_listed(past).await, "31 days is past 30");

    history.pass_after(Duration::from_secs(2 * DAY as u64)).await;

    assert!(!history.is_listed(near).await, "now 31 days old");
}

#[tokio::test(start_paused = true)]
async fn items_keep_the_newest_and_remove_the_oldest() {
    let history = History::start(Retention::Items(2), 100).await;
    let ids = [
        history.complete(4).await,
        history.complete(1).await,
        history.complete(3).await,
        history.complete(2).await,
    ];

    history.pass_after(EVERY).await;

    let kept = [history.is_listed(ids[0]).await, history.is_listed(ids[1]).await];
    let more = [history.is_listed(ids[2]).await, history.is_listed(ids[3]).await];
    assert_eq!([kept, more], [[false, true], [false, true]]);
}

#[tokio::test(start_paused = true)]
async fn only_finished_jobs_age() {
    let history = History::start(Retention::Days(1), 100).await;
    let failure = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let old = Some(START - 400 * DAY);
    let processing = State::PostProcessing { step: StepIndex(0) };
    let unfinished = [
        State::Queued,
        State::Starting,
        State::Resolving,
        State::Active,
        processing,
        failure,
        paused,
        State::Waiting,
        State::Verifying,
    ];
    let mut kept = vec![history.seed(State::Complete, None).await];
    for state in unfinished {
        kept.push(history.seed(state, old).await);
    }
    let removed = history.complete(400).await;

    history.pass_after(EVERY).await;

    for id in kept {
        assert!(history.is_listed(id).await, "{id} stays");
    }
    assert!(!history.is_listed(removed).await);
}

#[tokio::test(start_paused = true)]
async fn forever_removes_nothing() {
    let history = History::start(Retention::Forever, 100).await;
    let old = history.complete(5_000).await;

    history.pass_after(EVERY).await;

    assert!(history.is_listed(old).await);
}

#[tokio::test(start_paused = true)]
async fn a_pass_removes_one_batch_then_waits_before_the_next() {
    let history = History::start(Retention::Days(30), 3).await;
    for _ in 0..7 {
        history.complete(40).await;
    }
    let at = history.clock.elapsed() + EVERY;

    history.clock.advance_to(at);
    history.waits(at, PAUSE).await;
    assert_eq!(history.listed().await, 4, "one batch of three went");

    history.clock.advance(PAUSE);
    let at = at + PAUSE;
    history.waits(at, PAUSE).await;
    assert_eq!(history.listed().await, 1);

    history.clock.advance(PAUSE);
    history.finished_pass(at + PAUSE).await;
    assert_eq!(history.listed().await, 0);
}

#[tokio::test(start_paused = true)]
async fn setting_the_policy_applies_it_at_once() {
    let history = History::start(Retention::Forever, 100).await;
    let old = history.complete(40).await;
    history.pass_after(EVERY).await;
    assert!(history.is_listed(old).await);
    history.clock.advance(PAUSE);
    let at = history.clock.elapsed();

    history.patch("30d").await;
    history.finished_pass(at).await;

    assert!(!history.is_listed(old).await);
}

#[tokio::test(start_paused = true)]
async fn resetting_the_policy_applies_it_at_once() {
    let history = History::start(Retention::Days(30), 100).await;
    history.patch("forever").await;
    let old = history.complete(40).await;
    history.pass_after(EVERY).await;
    assert!(history.is_listed(old).await);
    history.clock.advance(PAUSE);
    let at = history.clock.elapsed();

    let keys = Some(vec!["history.retention".to_owned()]);
    history.fixture.engine.reset_settings(keys).await.expect("reset");
    history.finished_pass(at).await;

    assert!(!history.is_listed(old).await, "back to 30 days");
}

#[tokio::test(start_paused = true)]
async fn a_policy_set_to_forever_stops_a_pass_between_batches() {
    let history = History::start(Retention::Days(30), 3).await;
    for _ in 0..7 {
        history.complete(40).await;
    }
    let at = history.clock.elapsed() + EVERY;
    history.clock.advance_to(at);
    history.waits(at, PAUSE).await;

    history.patch("forever").await;
    history.clock.advance(PAUSE);
    history.finished_pass(at + PAUSE).await;

    assert_eq!(history.listed().await, 4);
}

#[tokio::test(start_paused = true)]
async fn a_removed_job_is_announced_and_leaves_no_context_or_search_words() {
    let history = History::start(Retention::Days(30), 100).await;
    let old = history.complete(40).await;
    let kept = history.complete(1).await;
    let sealed = SealedContext {
        nonce: vec![1; 24],
        ciphertext: vec![2; 32],
    };
    let seal = StateWrite::PutRequestContext { job: old, sealed };
    history.fixture.state.commit(vec![seal]).await.expect("seal");
    let query = JobQuery {
        filter: JobMatch {
            text: Some(SearchText::parse("file.bin").expect("text")),
            ..JobMatch::default()
        },
        order: JobOrder::default(),
        after: None,
        limit: 10,
    };
    let found = history.fixture.state.find_jobs(&query).await.expect("find");
    assert_eq!(found.jobs.len(), 2);

    history.pass_after(EVERY).await;

    let found = history.fixture.state.find_jobs(&query).await.expect("find");
    assert_eq!(
        found.jobs.iter().map(|job| job.id).collect::<Vec<_>>(),
        vec![kept]
    );
    assert_eq!(
        history.fixture.state.request_context(old).await.expect("read"),
        None
    );
    let events = history.fixture.events.events();
    assert!(events.contains(&DomainEvent::JobRemoved { job: old }));
    assert!(!events.contains(&DomainEvent::JobRemoved { job: kept }));
}

#[tokio::test(start_paused = true)]
async fn a_removed_job_takes_its_log_and_leaves_its_file_on_disk() {
    let history = History::start(Retention::Days(30), 100).await;
    let add = bw_app::AddJob {
        input: bw_core::locator::Locator::parse(support::URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = history.fixture.engine.add(add).await.expect("add").id;
    history.fixture.wait_for_state(id, State::Complete).await;
    assert!(!history.fixture.logged(id).await.is_empty());
    // Completed before the first hold began, it starts to age at the next.
    history.passes_until(Duration::from_secs(2 * 3_600)).await;

    history.pass_after(Duration::from_secs(31 * DAY as u64)).await;

    assert!(!history.is_listed(id).await);
    let log = history.fixture.state.job_log(id, None).await.expect("log");
    assert!(log.entries.is_empty(), "{:?}", log.entries);
    let file = support::folder().join("file.bin");
    assert_eq!(
        history.fixture.storage.file(&file).as_deref(),
        Some(&support::body()[..])
    );
    assert_eq!(history.fixture.storage.trashed(&file), None);
}
