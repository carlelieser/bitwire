//! `tls.insecure_hosts` end to end over the real HTTP adapter and a server
//! with a self-signed certificate: the download fails with `tls` until the
//! host is listed, completes once it is, and fails again on the next
//! attempt once the host is removed, though a connection to it is pooled.
//! The clock never moves, so no timeout or backoff can decide an outcome.

use std::sync::Arc;

use crate::support::until;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, Ports, Settings};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::{JobErrorKind, State};
use bw_core::locator::Locator;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink};
use bw_testkit::server::{FaultServer, Resource};

const BODY: &[u8] = b"served over a self-signed certificate";

struct Download {
    engine: Engine,
    folder: tempfile::TempDir,
}

impl Download {
    async fn start() -> Self {
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let folder = tempfile::tempdir().expect("temp dir");
        let ports = Ports {
            plugins: std::sync::Arc::new(bw_testkit::fakes::NoPlugins::default()),
            state: Arc::new(MemoryState::default()),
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
            instance: bw_testkit::fakes::TEST_INSTANCE,
        };
        let settings = Settings::new(folder.path().to_owned());
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self { engine, folder }
    }

    async fn add(&self, input: Locator) -> JobId {
        let add = AddJob {
            input,
            directory: None,
            queue: None,
        };
        self.engine.add(add).await.expect("add").id
    }

    async fn list(&self, hosts: &[&str]) {
        let patch = SettingsPatch {
            insecure_hosts: Some(hosts.iter().map(|host| (*host).to_owned()).collect()),
            ..SettingsPatch::default()
        };
        self.engine.patch_settings(&patch).await.expect("patch");
    }

    async fn state(&self, id: JobId) -> State {
        self.engine.job(id).await.expect("job").state
    }

    async fn ended(&self, id: JobId) -> State {
        until(|| async { is_ended(self.state(id).await) }).await;
        self.state(id).await
    }
}

fn is_ended(state: State) -> bool {
    matches!(state, State::Complete | State::Failed(_))
}

fn failed_kind(state: State) -> Option<JobErrorKind> {
    match state {
        State::Failed(failure) => Some(failure.kind),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_self_signed_host_downloads_only_while_it_is_listed() {
    let server = FaultServer::start_self_signed().await;
    server.serve("/first.bin", Resource::new(BODY));
    server.serve("/second.bin", Resource::new(BODY));
    let download = Download::start().await;

    let first = download.add(Locator::Url(server.url("/first.bin"))).await;
    assert_eq!(failed_kind(download.ended(first).await), Some(JobErrorKind::Tls));

    download.list(&["127.0.0.1"]).await;
    download.engine.retry(first, false).await.expect("retry");
    assert_eq!(download.ended(first).await, State::Complete);
    let saved = std::fs::read(download.folder.path().join("first.bin")).expect("downloaded file");
    assert_eq!(saved, BODY);

    download.list(&[]).await;
    let second = download.add(Locator::Url(server.url("/second.bin"))).await;
    assert_eq!(failed_kind(download.ended(second).await), Some(JobErrorKind::Tls));
}

/// A sidecar file is fetched as the download is: over a self-signed
/// certificate only while its host is listed.
#[tokio::test(flavor = "multi_thread")]
async fn a_sidecar_on_a_self_signed_host_is_read_only_while_it_is_listed() {
    let server = FaultServer::start_self_signed().await;
    let digest = "ab".repeat(32);
    server.serve("/file.bin", Resource::new(BODY));
    server.serve("/file.bin.sha256", Resource::new(format!("{digest}  file.bin\n")));
    let download = Download::start().await;
    let discovering = SettingsPatch {
        sidecar_discovery: Some(true),
        ..SettingsPatch::default()
    };
    download.engine.patch_settings(&discovering).await.expect("patch");
    let input = Locator::Url(server.url("/file.bin"));

    let refused = download.engine.published_checksum(&input).await;
    download.list(&["127.0.0.1"]).await;
    let listed = download.engine.published_checksum(&input).await;

    assert_eq!(refused, None);
    let listed = listed.expect("a published checksum");
    assert_eq!(listed.checksum.expected.to_hex(), digest);
}
