//! Digests end to end over the real HTTP adapter and SHA-256 verifier: a
//! response whose `Content-Digest` is wrong is fetched again, and the file
//! is placed only once that digest, `Repr-Digest`, and the user's checksum
//! all match. A checksum published next to the URL is found only while
//! `checksum.sidecar_discovery` is on. The clock moves only when the test
//! moves it, after the job waits out its backoff.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_digest::DigestVerifier;
use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, Engine, Layers, NewJob, Ports, Settings};
use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::time::Timestamp;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryState, RecordingSink};
use bw_testkit::server::{DigestField, FaultServer, Resource};
use sha2::Digest;

const PATH: &str = "/files/data.bin";
/// Under two minimum segments, so one connection fetches it all.
const SIZE: u64 = 1024 * 1024;
const SECOND: Duration = Duration::from_secs(1);

struct Download {
    server: FaultServer,
    clock: Arc<ManualClock>,
    engine: Engine,
    body: Vec<u8>,
    folder: tempfile::TempDir,
}

impl Download {
    async fn start(settings: impl FnOnce(Settings) -> Settings) -> Self {
        let server = FaultServer::start().await;
        let body: Vec<u8> = (0..SIZE).map(|index| (index % 251) as u8).collect();
        let resource = Resource {
            digests: vec![DigestField::ReprDigest, DigestField::ContentDigest],
            ..Resource::new(body.clone())
        };
        server.serve(PATH, resource);
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let folder = tempfile::tempdir().expect("temp dir");
        let ports = Ports {
            state: Arc::new(MemoryState::default()),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock: clock.clone(),
            events: Arc::new(RecordingSink::default()),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(DigestVerifier::default())],
        };
        let settings = settings(Settings {
            checkpoint_interval: Duration::from_secs(3_600),
            ..Settings::new(folder.path().to_owned())
        });
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        Self {
            server,
            clock,
            engine,
            body,
            folder,
        }
    }

    fn locator(&self, path: &str) -> Locator {
        Locator::Url(self.server.url(path))
    }

    async fn add(&self, checksum: Checksum) -> JobId {
        let job = AddJob {
            input: self.locator(PATH),
            directory: None,
            queue: None,
        };
        let new = NewJob {
            checksums: vec![checksum],
            ..job.into()
        };
        self.engine.add(new).await.expect("add").id
    }

    async fn state(&self, id: JobId) -> State {
        self.engine.job(id).await.expect("job").state
    }

    fn ranges_asked(&self) -> Vec<Option<String>> {
        let requests = self.server.requests().into_iter();
        requests.map(|request| request.range).collect()
    }
}

/// Lets the engine and the server run until `condition` holds. Nothing
/// here moves the clock, so how long this takes changes no outcome.
async fn until<F: Future<Output = bool>>(condition: impl Fn() -> F) {
    while !condition().await {
        tokio::task::yield_now().await;
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_content_digest_is_fetched_again_before_the_file_is_placed() {
    let download = Download::start(|settings| settings).await;
    let full = format!("bytes=0-{}", SIZE - 1);
    download.server.wrong_content_digest(PATH, &full);
    let hex = sha256_hex(&download.body);
    let user = Checksum::whole_file(Algorithm::Sha256, &hex, ChecksumOrigin::User).expect("checksum");

    let id = download.add(user).await;
    let has_halted = || async {
        let state = download.state(id).await;
        state == State::Waiting || state.is_terminal()
    };
    until(has_halted).await;
    assert_eq!(
        download.state(id).await,
        State::Waiting,
        "the range was not fetched again"
    );
    let file = download.folder.path().join("data.bin");
    assert!(!file.exists(), "placed before its range was fetched again");
    let failed = download.engine.segments(id).await.expect("segments").failed;
    assert_eq!(failed, vec![(0..SIZE)]);
    let backoff = download.clock.sleeping(|sleeper| sleeper.due < SECOND).await;
    download.clock.advance_to(backoff.due);
    until(|| async { download.state(id).await == State::Complete }).await;

    let probe = Some("bytes=0-0".to_owned());
    assert_eq!(
        download.ranges_asked(),
        [probe.clone(), Some(full.clone()), probe, Some(full)]
    );
    assert_eq!(std::fs::read(file).expect("downloaded file"), download.body);
    let job = download.engine.job(id).await.expect("job");
    let origins: Vec<_> = job.checksums.iter().map(|checksum| checksum.origin).collect();
    assert_eq!(origins, [ChecksumOrigin::User, ChecksumOrigin::Header]);
    assert!(
        job.checksums.iter().all(Checksum::is_verified),
        "{:?}",
        job.checksums
    );
}

fn sidecar_resource(text: String) -> Resource {
    Resource::new(text.into_bytes())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_published_checksum_is_read_from_the_sibling_file() {
    let download = Download::start(|settings| Settings {
        sidecar_discovery: true,
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    download.server.serve(
        "/files/data.bin.sha256",
        sidecar_resource(format!("{hex} *data.bin\n")),
    );

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    let published = published.expect("a published checksum");
    assert_eq!(published.checksum.expected.to_hex(), hex);
    assert_eq!(published.checksum.origin, ChecksumOrigin::Sidecar);
    assert_eq!(published.url, download.server.url("/files/data.bin.sha256"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_list_in_the_folder_is_read_when_no_sibling_answers() {
    let download = Download::start(|settings| Settings {
        sidecar_discovery: true,
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    let other = sha256_hex(b"another file");
    let sums = format!("{other}  other.bin\n{hex}  data.bin\n");
    download.server.serve("/files/SHA256SUMS", sidecar_resource(sums));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published.map(|found| found.checksum.expected.to_hex()), Some(hex));
    let paths: Vec<String> = download
        .server
        .requests()
        .into_iter()
        .map(|request| request.path)
        .collect();
    assert_eq!(paths, ["/files/data.bin.sha256", "/files/SHA256SUMS"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_looked_for_while_discovery_is_off() {
    let download = Download::start(|settings| settings).await;
    let hex = sha256_hex(&download.body);
    download
        .server
        .serve("/files/data.bin.sha256", sidecar_resource(format!("{hex}\n")));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published, None);
    assert!(download.server.requests().is_empty(), "a request went out");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sidecar_longer_than_its_limit_is_not_read() {
    let download = Download::start(|settings| Settings {
        sidecar_discovery: true,
        ..settings
    })
    .await;
    let hex = sha256_hex(&download.body);
    let padded = format!("{hex}  data.bin\n{}", "#\n".repeat(32 * 1024));
    download
        .server
        .serve("/files/data.bin.sha256", sidecar_resource(padded));

    let published = download.engine.published_checksum(&download.locator(PATH)).await;

    assert_eq!(published, None);
}
