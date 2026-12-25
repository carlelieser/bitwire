//! A link probe's reason, end to end over the real HTTP adapter (#294,
//! #473): through a manual proxy that cannot be reached it reads "request
//! to <host> failed: the proxy could not be reached" and nothing after
//! it, the operating system's text staying in a job's own log; a proxy
//! that answers and refuses keeps its phrase; a direct connection that
//! fails reads as the same failure does on a job. A job through the
//! unreachable proxy keeps the system text in its log (#294).

use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;

use async_trait::async_trait;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::{HttpProtocol, NameLookup};
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::proxy::{ProxyKind, ProxyMode};
use bw_core::request::RequestContext;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink};
use bw_testkit::server::{FakeProxy, ProxyAnswer, ProxyProtocol};
use tokio::net::TcpListener;

use crate::support::until;

/// A host that is neither loopback nor bypassed, so a proxy would carry it.
const TARGET: &str = "files.example";

/// Knows [`TARGET`] as `127.0.0.1` and no other name.
#[derive(Debug)]
struct Lookups;

#[async_trait]
impl NameLookup for Lookups {
    async fn lookup(&self, host: &str) -> io::Result<Vec<IpAddr>> {
        match host == TARGET {
            true => Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]),
            false => Err(io::ErrorKind::NotFound.into()),
        }
    }
}

async fn engine(folder: &tempfile::TempDir) -> Engine {
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
    let http = HttpProtocol::over(Arc::new(Lookups), Vec::new(), clock.clone()).expect("client builds");
    let ports = Ports {
        plugins: Arc::new(bw_testkit::fakes::NoPlugins::default()),
        state: Arc::new(MemoryState::default()),
        storage: Arc::new(FsStorage::new()),
        protocols: vec![Arc::new(http)],
        clock,
        events: Arc::new(RecordingSink::default()),
        net_env: Arc::new(FakeNetEnv::default()),
        drives: Arc::new(bw_testkit::fakes::FakeDrives::default()),
        instance: bw_testkit::fakes::TEST_INSTANCE,
        verifiers: Vec::new(),
        credentials: Arc::new(bw_testkit::fakes::MemoryCredentials::default()),
        random: Arc::new(bw_testkit::fakes::SeededRandom::default()),
        trackers: Arc::new(bw_testkit::fakes::FakeTracker::default()),
    };
    let settings = Settings {
        max_attempts: 0,
        ..Settings::new(folder.path().to_owned())
    };
    Engine::start(ports, settings, Layers::default())
        .await
        .expect("the engine starts")
}

/// A port nothing listens on.
async fn closed_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    listener.local_addr().expect("address").port()
}

fn link(port: u16) -> Locator {
    Locator::parse(&format!("http://{TARGET}:{port}/data.bin")).expect("a link")
}

async fn through(engine: &Engine, kind: ProxyKind, host: &str, port: u16) {
    let patch = SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        proxy_type: Some(kind),
        proxy_host: Some(Some(host.to_owned())),
        proxy_port: Some(Some(port)),
        ..SettingsPatch::default()
    };
    engine.patch_settings(&patch).await.expect("accepted");
}

async fn probe_reason(engine: &Engine, input: Locator) -> String {
    let refused = engine.probe(input, RequestContext::default()).await;
    refused.expect_err("the probe fails").to_string()
}

/// What the job's own `error.message` says once it has failed.
async fn job_reason(engine: &Engine, input: Locator) -> String {
    let add = AddJob {
        input,
        directory: None,
        queue: None,
    };
    let id = engine.add(add).await.expect("add").id;
    until(|| async { engine.job(id).await.expect("job").state.is_terminal() }).await;
    let job = engine.job(id).await.expect("job");
    assert!(matches!(job.state, State::Failed(_)), "{:?}", job.state);
    job.failure_message().map(ToString::to_string).unwrap_or_default()
}

fn assert_no_system_text(reason: &str) {
    assert!(!reason.contains("os error"), "{reason}");
    assert!(!reason.contains("tcp connect error"), "{reason}");
}

const UNREACHABLE: &str = "request to files.example failed: the proxy could not be reached";

#[tokio::test]
async fn a_probe_through_a_proxy_that_refuses_connections_shows_no_system_text() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = engine(&folder).await;
    through(&engine, ProxyKind::Http, "127.0.0.1", closed_port().await).await;

    let reason = probe_reason(&engine, link(80)).await;

    assert_eq!(reason, UNREACHABLE);
    assert_no_system_text(&reason);
}

#[tokio::test]
async fn a_probe_through_a_proxy_whose_name_does_not_resolve_shows_no_system_text() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = engine(&folder).await;
    through(&engine, ProxyKind::Socks5, "proxy.example", 1080).await;

    let reason = probe_reason(&engine, link(80)).await;

    assert_eq!(reason, UNREACHABLE);
    assert_no_system_text(&reason);
}

#[tokio::test]
async fn a_job_through_a_proxy_that_refuses_connections_keeps_the_system_text() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = engine(&folder).await;
    through(&engine, ProxyKind::Http, "127.0.0.1", closed_port().await).await;

    let reason = job_reason(&engine, link(80)).await;

    assert!(reason.starts_with(UNREACHABLE), "{reason}");
    assert!(reason.contains("os error"), "{reason}");
}

#[tokio::test]
async fn a_probe_through_a_proxy_that_answers_and_refuses_keeps_its_phrase() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = engine(&folder).await;
    let upstream = SocketAddr::from((Ipv4Addr::LOCALHOST, 9));
    let proxy = FakeProxy::start(ProxyProtocol::Socks5, upstream, ProxyAnswer::Reply(5)).await;
    through(&engine, ProxyKind::Socks5, "127.0.0.1", proxy.address().port()).await;

    let reason = probe_reason(&engine, link(80)).await;

    assert_eq!(
        reason,
        "request to files.example failed: the proxy would not connect: connection refused"
    );
}

#[tokio::test]
async fn a_probe_with_no_proxy_that_fails_to_connect_reads_as_the_job_does() {
    let folder = tempfile::tempdir().expect("temp dir");
    let engine = engine(&folder).await;
    let input = link(closed_port().await);

    let probed = probe_reason(&engine, input.clone()).await;
    let job = job_reason(&engine, input).await;

    assert_eq!(probed, job);
    assert!(
        probed.starts_with("request to files.example failed: "),
        "{probed}"
    );
}
