//! Manual proxy mode without a host or port, end to end over the real
//! HTTP adapter (ARCHITECTURE §12.4): set by the policy or a variable, the
//! engine starts and a download fails as `network` / `proxy_unreachable`,
//! and the server, which counts every connection it accepts, accepts none.
//! The clock never moves and a failure is final, so no backoff decides it.

use std::ffi::OsString;
use std::sync::Arc;

use crate::support::until;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::ports::{FailureDetail, ManagedPolicy, StatePort, StateWrite};
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink};
use bw_testkit::server::{FaultServer, Resource};
use serde_json::{Value, json};

const PATH: &str = "/data.bin";

/// How a job ended: its failure's kind and detail.
type Outcome = (Option<JobErrorKind>, Option<FailureDetail>);

const CLOSED: Outcome = (Some(JobErrorKind::Network), Some(FailureDetail::ProxyUnreachable));

fn policy_of(values: Value) -> Layers {
    let Value::Object(values) = values else {
        panic!("an object");
    };
    let policy = ManagedPolicy {
        origin: "/etc/bitwire/policy.toml".to_owned(),
        values,
        ..ManagedPolicy::default()
    };
    Layers {
        policy: Some(policy),
        ..Layers::default()
    }
}

async fn start(layers: Layers, state: Arc<MemoryState>, folder: &tempfile::TempDir) -> Engine {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let ports = Ports {
        plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state,
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
        clock,
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        verifiers: Vec::new(),
        credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
    };
    let settings = Settings {
        max_attempts: 0,
        ..Settings::new(folder.path().to_owned())
    };
    match Engine::start(ports, settings, layers).await {
        Ok(engine) => engine,
        Err(refused) => panic!("the engine refused to start: {refused}"),
    }
}

async fn failed(engine: &Engine, id: JobId) -> Outcome {
    let is_ended = || async { engine.job(id).await.expect("job").state.is_terminal() };
    until(is_ended).await;
    let job = engine.job(id).await.expect("job");
    let kind = match job.state {
        State::Failed(failure) => Some(failure.kind),
        _ => None,
    };
    (kind, job.error_detail)
}

/// A download under `layers` with `state` stored, and the connections the
/// server accepted by its end.
async fn download(layers: Layers, state: Arc<MemoryState>) -> (Outcome, u64) {
    let server = FaultServer::start().await;
    server.serve(PATH, Resource::new(b"never sent".as_slice()));
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = start(layers, state, &folder).await;
    let add = AddJob {
        input: Locator::Url(server.url(PATH)),
        directory: None,
        queue: None,
    };
    let id = engine.add(add).await.expect("add").id;
    let outcome = failed(&engine, id).await;
    (outcome, server.connections().accepted)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_manual_mode_without_a_host_fails_a_download_without_connecting() {
    let layers = policy_of(json!({ "proxy.mode": "manual" }));

    let (outcome, accepted) = download(layers, Arc::default()).await;

    assert_eq!(outcome, CLOSED);
    assert_eq!(accepted, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_manual_mode_with_a_stored_host_alone_fails_a_download_without_connecting() {
    let state = Arc::new(MemoryState::default());
    let host = StateWrite::PutSetting {
        key: "proxy.manual.host".to_owned(),
        value: "\"10.0.0.1\"".to_owned(),
    };
    state.commit(vec![host]).await.expect("store");
    let layers = policy_of(json!({ "proxy.mode": "manual" }));

    let (outcome, accepted) = download(layers, state).await;

    assert_eq!(outcome, CLOSED);
    assert_eq!(accepted, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_variable_manual_mode_without_a_host_fails_a_download_without_connecting() {
    let layers = Layers {
        environment: vec![("BITWIRE_PROXY_MODE".to_owned(), OsString::from("manual"))],
        ..Layers::default()
    };

    let (outcome, accepted) = download(layers, Arc::default()).await;

    assert_eq!(outcome, CLOSED);
    assert_eq!(accepted, 0);
}
