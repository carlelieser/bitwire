//! `history.retention` (FEATURES F-3.4): finished jobs leave the history
//! once the policy has run out for them. Time is a manual clock, so each
//! pass runs at a moment the test picks and ends where its next timer is
//! set; the wall clock can be moved apart from it.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use bw_app::{Pace, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::ports::{ClockPort, DomainEvent, JobMatch, JobQuery, SealedContext, StatePort, StateWrite};
use bw_core::retention::Retention;
use bw_core::search::SearchText;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{ManualClock, Sleeper};
use support::{Fixture, GatedProtocol, Setup, active_job, settings, within};

const START: i64 = 1_700_000_000;
const DAY: i64 = 86_400;
const EVERY: Duration = Duration::from_secs(900);
const PAUSE: Duration = Duration::from_secs(1);
const SEEN: &str = "history.seen";

/// The manual clock with a wall time the test can set apart from it.
struct Skewed {
    inner: ManualClock,
    skew: AtomicI64,
}

#[async_trait]
impl ClockPort for Skewed {
    fn now(&self) -> Instant {
        self.inner.now()
    }

    fn wall(&self) -> Timestamp {
        Timestamp(self.inner.wall().0 + self.skew.load(Ordering::SeqCst))
    }

    async fn sleep(&self, duration: Duration) {
        self.inner.sleep(duration).await;
    }
}

struct History {
    fixture: Fixture,
    clock: Arc<Skewed>,
    next: AtomicU64,
}

fn pace(batch: usize) -> Pace {
    Pace {
        every: EVERY,
        batch,
        pause: PAUSE,
    }
}

impl History {
    async fn start(policy: Retention, batch: usize) -> Self {
        Self::start_on(Setup::default(), policy, batch, 0).await
    }

    /// An engine whose wall clock is `skew` seconds off from the start.
    async fn start_on(setup: Setup, policy: Retention, batch: usize, skew: i64) -> Self {
        let clock = Arc::new(Skewed {
            inner: ManualClock::new(Timestamp(START)),
            skew: AtomicI64::new(skew),
        });
        let setup = Setup {
            clock: clock.clone(),
            settings: Settings {
                history_retention: policy,
                retention_pace: pace(batch),
                ..settings()
            },
            ..setup
        };
        let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
        let history = Self {
            fixture,
            clock,
            next: AtomicU64::new(10),
        };
        history.finished_pass(Duration::ZERO).await;
        history
    }

    /// Waits for the pass that began `at` after the clock's start to end:
    /// it sets its next timer.
    async fn finished_pass(&self, at: Duration) {
        self.waits(at, EVERY).await;
    }

    /// Waits until a sleep of `length` began `at` after the clock's start.
    async fn waits(&self, at: Duration, length: Duration) {
        let begun = |sleeper: &Sleeper| sleeper.started == at && sleeper.due == at + length;
        let seen = within(self.clock.inner.sleeping(begun)).await;
        assert!(seen.is_some(), "no sleep of {length:?} began at {at:?}");
    }

    /// Moves time to `by` after its last move, and waits for the pass it wakes.
    async fn pass_after(&self, by: Duration) {
        let at = self.clock.inner.elapsed() + by;
        self.clock.inner.advance_to(at);
        self.finished_pass(at).await;
    }

    async fn seed(&self, state: State, completed: Option<i64>) -> JobId {
        let mut job = active_job(self.fixture.engine.default_queue());
        let id = JobId::from_parts(0, u128::from(self.next.fetch_add(1, Ordering::SeqCst)));
        job.id = id;
        job.state = state;
        job.completed_at = completed.map(Timestamp);
        let write = StateWrite::put_job(job);
        self.fixture.state.commit(vec![write]).await.expect("seed");
        id
    }

    /// A complete job that finished `days` days before the clock started.
    async fn complete(&self, days: i64) -> JobId {
        self.seed(State::Complete, Some(START - days * DAY)).await
    }

    async fn is_listed(&self, id: JobId) -> bool {
        self.fixture.state.job(id).await.expect("read").is_some()
    }

    async fn listed(&self) -> usize {
        self.fixture.state.jobs(None).await.expect("jobs").len()
    }

    async fn patch(&self, text: &str) {
        let patch = SettingsPatch {
            history_retention: Some(text.to_owned()),
            ..SettingsPatch::default()
        };
        self.fixture.engine.patch_settings(&patch).await.expect("patch");
    }

    fn set_skew(&self, seconds: i64) {
        self.clock.skew.store(seconds, Ordering::SeqCst);
    }

    async fn seen(&self) -> Option<String> {
        self.fixture.state.setting(SEEN).await.expect("read")
    }
}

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
    let kept = [
        history.seed(failure, old).await,
        history.seed(paused, old).await,
        history.seed(State::Waiting, old).await,
        history.seed(State::Verifying, old).await,
        history.seed(State::Complete, None).await,
    ];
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
    let at = history.clock.inner.elapsed() + EVERY;

    history.clock.inner.advance_to(at);
    history.waits(at, PAUSE).await;
    assert_eq!(history.listed().await, 4, "one batch of three went");

    history.clock.inner.advance(PAUSE);
    let at = at + PAUSE;
    history.waits(at, PAUSE).await;
    assert_eq!(history.listed().await, 1);

    history.clock.inner.advance(PAUSE);
    history.finished_pass(at + PAUSE).await;
    assert_eq!(history.listed().await, 0);
}

#[tokio::test(start_paused = true)]
async fn setting_the_policy_applies_it_at_once() {
    let history = History::start(Retention::Forever, 100).await;
    let old = history.complete(40).await;
    history.pass_after(EVERY).await;
    assert!(history.is_listed(old).await);
    history.clock.inner.advance(PAUSE);
    let at = history.clock.inner.elapsed();

    history.patch("30d").await;
    history.finished_pass(at).await;

    assert!(!history.is_listed(old).await);
}

#[tokio::test(start_paused = true)]
async fn a_policy_set_to_forever_stops_a_pass_between_batches() {
    let history = History::start(Retention::Days(30), 3).await;
    for _ in 0..7 {
        history.complete(40).await;
    }
    let at = history.clock.inner.elapsed() + EVERY;
    history.clock.inner.advance_to(at);
    history.waits(at, PAUSE).await;

    history.patch("forever").await;
    history.clock.inner.advance(PAUSE);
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
        after: None,
        limit: 10,
    };
    let found = history.fixture.state.find_jobs(&query).await.expect("find");
    assert_eq!(found.len(), 2);

    history.pass_after(EVERY).await;

    let found = history.fixture.state.find_jobs(&query).await.expect("find");
    assert_eq!(found.iter().map(|job| job.id).collect::<Vec<_>>(), vec![kept]);
    assert_eq!(
        history.fixture.state.request_context(old).await.expect("read"),
        None
    );
    let events = history.fixture.events.events();
    assert!(events.contains(&DomainEvent::JobRemoved { job: old }));
    assert!(!events.contains(&DomainEvent::JobRemoved { job: kept }));
}

#[tokio::test(start_paused = true)]
async fn a_wall_clock_set_far_forward_does_not_age_the_history_at_once() {
    let history = History::start(Retention::Days(30), 100).await;
    let young = history.complete(1).await;
    history.set_skew(365 * DAY);

    history.pass_after(EVERY).await;

    assert!(history.is_listed(young).await);
    let believed = START + 900 + 3_600;
    assert_eq!(history.seen().await, Some(believed.to_string()));
}

#[tokio::test(start_paused = true)]
async fn a_wall_clock_set_back_keeps_the_history() {
    let history = History::start(Retention::Days(30), 100).await;
    let old = history.complete(40).await;
    history.set_skew(-400 * DAY);

    history.pass_after(EVERY).await;

    assert!(history.is_listed(old).await);
}

#[tokio::test(start_paused = true)]
async fn a_restart_does_not_believe_a_date_set_forward_while_off() {
    let first = History::start(Retention::Days(30), 100).await;
    let young = first.complete(29).await;
    let setup = Setup {
        state: Arc::clone(&first.fixture.state),
        storage: Arc::clone(&first.fixture.storage),
        ..Setup::default()
    };
    drop(first.fixture);

    let second = History::start_on(setup, Retention::Days(30), 100, 365 * DAY).await;

    assert!(second.is_listed(young).await);
}

#[tokio::test(start_paused = true)]
async fn the_file_of_a_removed_job_stays_on_disk() {
    let history = History::start(Retention::Days(30), 100).await;
    let add = bw_app::AddJob {
        input: bw_core::locator::Locator::parse(support::URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = history.fixture.engine.add(add).await.expect("add").id;
    history.fixture.wait_for_state(id, State::Complete).await;

    history.pass_after(Duration::from_secs(31 * DAY as u64)).await;

    assert!(!history.is_listed(id).await);
    let file = support::folder().join("file.bin");
    assert_eq!(
        history.fixture.storage.file(&file).as_deref(),
        Some(&support::body()[..])
    );
    assert_eq!(history.fixture.storage.trashed(&file), None);
}
