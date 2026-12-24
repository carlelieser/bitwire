//! A private download (FEATURES F-7.3) as it completes: its row goes in
//! the commit that records the end, with its request context, log, last
//! response, and add key; the event of that end still names it, and
//! `job.removed` follows; it takes no place in the history, teaches its
//! host nothing, and its link and key add again as new.

use std::sync::Arc;

use crate::support::faulty_state::FaultyState;
use crate::support::{Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, NewJob};
use bw_core::add_key::{AddKey, Fingerprint};
use bw_core::api::add::OnDuplicate;
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{AdapterFailure, DomainEvent, HostProfile, Retry, StatePort, StateWrite};
use bw_core::request::{RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_testkit::fakes::MemoryState;

const HOST: &str = "https://example.com:443";
const KEY: &str = "0f1e2d3c4b5a69788796a5b4c3d2e1f0";

fn private(key: Option<&str>) -> NewJob {
    let input = Locator::parse(URL).expect("URL");
    let context = RequestContext {
        cookies: Some(Secret::new("session=abc")),
        ..RequestContext::default()
    };
    let add = AddJob {
        input: input.clone(),
        directory: None,
        queue: None,
    };
    NewJob {
        context: context.bound_to(&input),
        key: key.map(|key| AddKey::parse(key).expect("a key")),
        is_private_download: true,
        ..add.into()
    }
}

fn is_removed(event: &DomainEvent, id: JobId) -> bool {
    matches!(event, DomainEvent::JobRemoved { job } if *job == id)
}

fn is_complete(event: &DomainEvent, id: JobId) -> bool {
    matches!(event, DomainEvent::JobState { job, current: State::Complete, .. } if *job == id)
}

async fn added(fixture: &Fixture, new: NewJob) -> JobId {
    let added = fixture.engine.add_all(vec![new], OnDuplicate::Error).await;
    added.expect("add").jobs[0].id
}

async fn ended(fixture: &Fixture, id: JobId) {
    let events = &fixture.events;
    fixture
        .until("the private job's end", || {
            events.events().iter().any(|event| is_complete(event, id))
        })
        .await;
}

#[tokio::test(start_paused = true)]
async fn a_private_job_leaves_the_store_in_the_commit_that_completes_it() {
    let inner = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::dying_after_completion(Arc::clone(&inner)));
    let setup = Setup {
        state: Arc::clone(&inner),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port).await;

    let id = added(&fixture, private(Some(KEY))).await;
    ended(&fixture, id).await;

    assert_eq!(
        inner.job(id).await.expect("read"),
        None,
        "the row outlived its end"
    );
    assert_eq!(inner.request_context(id).await.expect("read"), None);
    assert_eq!(inner.last_response(id).await.expect("read"), None);
    assert!(inner.job_log(id, None).await.expect("read").entries.is_empty());
    let key = AddKey::parse(KEY).expect("a key");
    assert!(inner.held_keys(&[key]).await.expect("read").is_empty());
}

#[tokio::test(start_paused = true)]
async fn its_end_names_it_and_then_tells_of_its_removal() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let id = added(&fixture, private(None)).await;
    ended(&fixture, id).await;
    fixture
        .until("job.removed", || {
            fixture.events.events().iter().any(|event| is_removed(event, id))
        })
        .await;

    let events = fixture.events.events();
    let end = events
        .iter()
        .position(|event| is_complete(event, id))
        .expect("the end");
    let DomainEvent::JobState { name, .. } = &events[end] else {
        unreachable!("the end is a state change");
    };
    assert_eq!(name, "file.bin", "the end names the job");
    let removed = events.iter().position(|event| is_removed(event, id));
    assert!(removed > Some(end), "job.removed follows the end");
    assert!(fixture.engine.job(id).await.is_err(), "job.get still finds it");
}

#[tokio::test(start_paused = true)]
async fn a_private_job_takes_no_place_in_the_history() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let id = added(&fixture, private(None)).await;
    ended(&fixture, id).await;

    assert_eq!(fixture.engine.job_counts().await.expect("counts").all, 0);
    let order = fixture.state.setting("history.completions").await.expect("read");
    assert_eq!(order, None, "a place was handed out");
}

#[tokio::test(start_paused = true)]
async fn its_link_and_its_key_add_again_as_new_once_it_ends() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let first = added(&fixture, private(Some(KEY))).await;
    ended(&fixture, first).await;

    let again = fixture
        .engine
        .add_all(vec![private(Some(KEY))], OnDuplicate::Error)
        .await;

    let again = again.expect("no duplicate and no key holds it");
    assert!(again.same_add.is_empty());
    assert_ne!(again.jobs[0].id, first);
}

#[tokio::test(start_paused = true)]
async fn a_private_rows_fingerprint_says_it_is_private() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let key = AddKey::parse(KEY).expect("a key");
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let row = NewJob {
        key: Some(key.clone()),
        is_private_download: true,
        ..add.into()
    };

    added(&fixture, row).await;

    let form = format!(
        r#"{{"checksums":[],"input":"{URL}","private":true,"request":{{"answers":[],"headers":[]}}}}"#
    );
    let held = fixture.state.held_keys(&[key]).await.expect("read");
    let stored: Vec<Fingerprint> = held.iter().map(|held| held.fingerprint).collect();
    assert_eq!(stored, [Fingerprint::of(form.as_bytes())]);
}

#[tokio::test(start_paused = true)]
async fn a_private_job_teaches_its_host_nothing() {
    let state = Arc::new(MemoryState::default());
    let learned = HostProfile {
        connections: 1,
        updated_at: Timestamp(1_000),
    };
    let write = StateWrite::PutHostProfile {
        host: HOST.to_owned(),
        profile: learned,
    };
    state.commit(vec![write]).await.expect("seed");
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;

    let id = added(&fixture, private(None)).await;
    ended(&fixture, id).await;

    let profile = state.host_profile(HOST).await.expect("read");
    assert_eq!(profile, Some(learned), "the profile changed");
}

#[tokio::test(start_paused = true)]
async fn the_engine_log_names_a_private_job_by_its_id_and_never_its_host() {
    let inner = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::corrupting_last_responses(Arc::clone(&inner)));
    let setup = Setup {
        state: Arc::clone(&inner),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port).await;
    let mut warnings = fixture.engine.warnings();
    let expired = AdapterFailure::new(JobErrorKind::LinkExpired, Retry::Fatal, "403");
    fixture.protocol.fail_next_probe(expired);
    let id = added(&fixture, private(None)).await;
    fixture
        .wait_for(id, |job| matches!(job.state, State::Failed(_)))
        .await;

    let read = fixture.engine.last_response(id).await.expect("read as none");
    fixture.engine.retry(id, false).await.expect("retry");
    ended(&fixture, id).await;

    assert_eq!(read, None);
    let mut lines = Vec::new();
    while let Ok(line) = warnings.try_recv() {
        lines.push(line);
    }
    assert!(
        lines.iter().any(|line| line.contains(&id.to_string())),
        "{lines:?}"
    );
    assert!(
        !lines.iter().any(|line| line.contains("example.com")),
        "{lines:?}"
    );
}
