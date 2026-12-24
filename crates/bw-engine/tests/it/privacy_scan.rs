//! A-76's scan (FEATURES F-7.3), on the real store, HTTP adapter and file
//! system: every line the engine hands its host to log
//! (`Engine::warnings()`) names a job by its id and an error by its kind,
//! never a stored value, an error's text, a job's path, or the home
//! folder. Each value a job can leak holds the sentinel: the link, the file
//! and folder names, a header's name and value, the cookie, the sign-in's
//! realm and user, the validator, and, damaged, the last response, the
//! validator, a log event, the host profile and the history marks. The
//! store refuses a write with a text holding the sentinel and the home
//! folder; a name is taken, a link has no adapter, and a folder cannot be
//! made.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bw_adapter_fs::FsStorage;
use bw_adapter_http::HttpProtocol;
use bw_app::{AddJob, AppError, Engine, Layers, NewJob, Ports, Settings};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::path::ConflictPolicy;
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_core::time::Timestamp;
use bw_store_sqlite::SqliteStore;
use bw_testkit::fakes::{FakeNetEnv, ManualClock, MemoryCredentials, NoPlugins, RecordingSink, SeededRandom};
use bw_testkit::server::{FaultServer, Resource, Scheme, SignIn};
use rusqlite::Connection;
use tokio::sync::broadcast;

use crate::support::Watched;
use crate::support::sign_in::body;

const SENTINEL: &str = "s3nt1nel";
const SERVED: &str = "/s3nt1nel/s3nt1nel-file.bin";
const SIGNED: &str = "/s3nt1nel/s3nt1nel-signed.bin";
const NAME: &str = "s3nt1nel-name.bin";
/// The marks a start reads (FEATURES F-3.4), each damaged to the sentinel.
const MARKS: &[&str] = &[
    "history.seen",
    "history.highest",
    "history.pending",
    "history.ageing",
    "history.read",
    "history.completions",
];

/// One run of the engine over the database in `data`.
struct Run {
    clock: Arc<ManualClock>,
    events: Arc<RecordingSink>,
    engine: Engine,
    warnings: broadcast::Receiver<String>,
}

impl Run {
    async fn start(data: &Path, folder: &Path) -> Self {
        let store = SqliteStore::open(&data.join("bitwire.db")).expect("open");
        let events = Arc::new(RecordingSink::default());
        let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000)));
        let ports = Ports {
            plugins: Arc::new(NoPlugins::default()),
            state: Arc::new(store),
            storage: Arc::new(FsStorage::new()),
            protocols: vec![Arc::new(HttpProtocol::new(clock.clone()).expect("client builds"))],
            clock: clock.clone(),
            events: events.clone(),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: Vec::new(),
            credentials: Arc::new(MemoryCredentials::default()),
            random: Arc::new(SeededRandom::default()),
        };
        let settings = Settings::new(folder.to_owned());
        let engine = Engine::start(ports, settings, Layers::default())
            .await
            .expect("engine starts");
        let warnings = engine.warnings();
        Self {
            clock,
            events,
            engine,
            warnings,
        }
    }

    async fn ended(&self, id: JobId) -> State {
        let watched = Watched {
            engine: &self.engine,
            events: &self.events,
        };
        watched
            .reaches(id, |state| matches!(state, State::Complete | State::Failed(_)))
            .await
    }

    /// Stops the engine, and gives every line it logged in this run.
    async fn stopped(mut self) -> Vec<String> {
        self.engine.stop().await;
        std::iter::from_fn(|| self.warnings.try_recv().ok()).collect()
    }
}

fn add(input: &str, directory: Option<&Path>) -> AddJob {
    AddJob {
        input: Locator::parse(input).expect("a link"),
        directory: directory.map(Path::to_owned),
        queue: None,
    }
}

fn raw(data: &Path) -> Connection {
    Connection::open(data.join("bitwire.db")).expect("raw open")
}

/// Fails the test on a line holding the sentinel or any form of `home`.
fn assert_private(lines: &[String], home: &Path) {
    let canonical = home.canonicalize().expect("home");
    let homes = [home, canonical.as_path()].map(|home| home.to_string_lossy().to_lowercase());
    for line in lines {
        let line = line.to_lowercase();
        assert!(!line.contains(SENTINEL), "a line leaks: {line}");
        for home in &homes {
            assert!(
                !line.contains(home.as_str()),
                "a line names the home folder: {line}"
            );
        }
    }
}

/// The folders under a home of the test's own, and a server whose answers
/// hold the sentinel.
struct Scene {
    _root: tempfile::TempDir,
    home: PathBuf,
    data: PathBuf,
    folder: PathBuf,
    chosen: PathBuf,
    server: FaultServer,
}

impl Scene {
    async fn new() -> Self {
        let root = tempfile::tempdir().expect("temp dir");
        let home = root.path().join("h0me-of-al");
        let data = home.join("data");
        let folder = home.join(format!("{SENTINEL}-downloads"));
        let chosen = folder.join(format!("{SENTINEL}-folder"));
        std::fs::create_dir_all(&data).expect("data folder");
        std::fs::create_dir_all(&chosen).expect("chosen folder");
        let server = FaultServer::start().await;
        let served = Resource {
            etag: Some(format!("\"{SENTINEL}-etag\"")),
            ..Resource::new(body())
        };
        server.serve(SERVED, served);
        server.serve(SIGNED, Resource::new(body()));
        let sign_in = SignIn {
            realm: format!("{SENTINEL}-realm"),
            ..SignIn::new(&[Scheme::Basic], &user(), "the-password")
        };
        server.protect(SIGNED, sign_in);
        Self {
            _root: root,
            home,
            data,
            folder,
            chosen,
            server,
        }
    }

    fn link(&self, path: &str) -> String {
        self.server.url(path).to_string()
    }
}

fn user() -> String {
    format!("{SENTINEL}-user")
}

/// A job whose name, folder, link, headers and cookie hold the sentinel,
/// answered with an ETag that holds it; and one refused its sign-in, as
/// the sentinel user, by a realm that holds it.
async fn leaky_jobs(run: &Run, scene: &Scene) -> JobId {
    let answered = NewJob {
        name: Some(NAME.to_owned()),
        context: RequestContext {
            cookies: Some(Secret::new(format!("session={SENTINEL}-cookie"))),
            headers: vec![(
                format!("X-{SENTINEL}-Header"),
                Secret::new(format!("{SENTINEL}-value")),
            )],
            ..RequestContext::default()
        },
        ..add(&scene.link(SERVED), Some(&scene.chosen)).into()
    };
    let answered = run.engine.add(answered).await.expect("add").id;
    assert_eq!(run.ended(answered).await, State::Complete);
    let password = Login::Password {
        user_name: Secret::new(user()),
        password: Secret::new("not-the-password"),
    };
    let refused_sign_in = NewJob {
        context: RequestContext {
            credentials: Some(Credentials {
                login: password,
                can_send_unencrypted: true,
            }),
            ..RequestContext::default()
        },
        ..add(&scene.link(SIGNED), None).into()
    };
    let refused_sign_in = run.engine.add(refused_sign_in).await.expect("add").id;
    run.ended(refused_sign_in).await;
    answered
}

/// A name taken, a link no adapter takes, and a folder that cannot be made.
async fn refusals(run: &Run, scene: &Scene) {
    let taken = NewJob {
        name: Some(NAME.to_owned()),
        conflict: Some(ConflictPolicy::Skip),
        ..add(&scene.link(SERVED), Some(&scene.chosen)).into()
    };
    let taken = run.engine.add(taken).await;
    assert!(matches!(taken, Err(AppError::NameTaken(_))), "{taken:?}");
    let no_adapter = add(&format!("gopher://{SENTINEL}.example/{SENTINEL}"), None);
    let no_adapter = run.engine.add(no_adapter).await;
    assert!(
        matches!(no_adapter, Err(AppError::Unsupported { .. })),
        "{no_adapter:?}"
    );
    let blocked = scene.folder.join(format!("{SENTINEL}-blocked"));
    std::fs::write(&blocked, b"a file where a folder goes").expect("blocking file");
    let unmade = add(&scene.link(SERVED), Some(&blocked.join(SENTINEL)));
    if let Ok(unmade) = run.engine.add(unmade).await {
        run.ended(unmade.id).await;
    }
}

/// From now on the store refuses each settings write with a text that
/// holds the sentinel and the home folder.
fn refuse_settings_writes(scene: &Scene) {
    let refusal = format!("{SENTINEL} refused at {}", scene.home.display());
    raw(&scene.data)
        .execute_batch(&format!(
            "CREATE TRIGGER refused_insert BEFORE INSERT ON settings BEGIN SELECT RAISE(ABORT, '{refusal}'); END;
             CREATE TRIGGER refused_update BEFORE UPDATE ON settings BEGIN SELECT RAISE(ABORT, '{refusal}'); END;"
        ))
        .expect("refusing triggers");
}

/// Lets settings be written again, and damages, to a value holding the
/// sentinel, the job's last response, validator and a log event, the
/// host's profile, and every history mark.
fn damage(scene: &Scene, job: &str) {
    let damage = raw(&scene.data);
    damage
        .execute_batch("DROP TRIGGER refused_insert; DROP TRIGGER refused_update;")
        .expect("drop triggers");
    let value = format!("{{\"{SENTINEL}\": \"{SENTINEL}");
    for sql in [
        "UPDATE job_responses SET response = ?1 WHERE job_id = ?2",
        "UPDATE resources SET validator = ?1 WHERE job_id = ?2",
        "INSERT INTO events (at, kind, job_id, data) VALUES (1, 'added', ?2, ?1)",
    ] {
        damage.execute(sql, [value.as_str(), job]).expect("damage");
    }
    let profile =
        "INSERT OR REPLACE INTO host_profiles (host, profile, updated_at) VALUES ('127.0.0.1', ?1, 1)";
    damage
        .execute(profile, [&value])
        .expect("damage the host profile");
    for mark in MARKS {
        let sql = "INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)";
        damage
            .execute(sql, [mark, &value.as_str()])
            .expect("damage a mark");
    }
}

/// A run over the damage: the last response, the log, and a job on the
/// damaged host are read. Gives its lines and the log read's failure text.
async fn over_the_damage(scene: &Scene, answered: JobId) -> (Vec<String>, Option<String>) {
    let run = Run::start(&scene.data, &scene.folder).await;
    let response = run.engine.last_response(answered).await.expect("read");
    assert_eq!(response, None, "an unreadable last response reads as none");
    let unread = run.engine.job_and_log(answered, None).await.err();
    // An add the damage refuses is a refusal, not a line.
    if let Ok(again) = run.engine.add(add(&scene.link(SERVED), None)).await {
        run.ended(again.id).await;
    }
    (
        run.stopped().await,
        unread.map(|error| ToString::to_string(&error)),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_a_job_or_the_home_folder_reaches_the_log() {
    let scene = Scene::new().await;
    let first = Run::start(&scene.data, &scene.folder).await;
    let answered = leaky_jobs(&first, &scene).await;
    refusals(&first, &scene).await;
    refuse_settings_writes(&scene);
    first.clock.advance(Duration::from_secs(3_600));
    let first_lines = first.stopped().await;
    let job = answered.to_string();
    damage(&scene, &job);

    let (second_lines, unread) = over_the_damage(&scene, answered).await;

    let lines = [first_lines, second_lines].concat();
    assert_private(&lines, &scene.home);
    let read_as = |prefix: &str| lines.iter().any(|line| line.starts_with(prefix));
    assert!(read_as("history could not store the time"), "{lines:?}");
    assert!(read_as("history."), "no mark is named: {lines:?}");
    let named = lines.iter().any(|line| line.contains(&job));
    assert!(named, "the job is not named by its id: {lines:?}");
    let unread = unread.unwrap_or_default().to_lowercase();
    assert!(
        !unread.contains(SENTINEL),
        "a store error quotes a value: {unread}"
    );
}
