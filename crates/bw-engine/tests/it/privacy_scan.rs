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

mod stage;

use std::path::Path;
use std::sync::Arc;

use bw_app::{AppError, NewJob};
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::location::{Surroundings, locate};
use bw_core::own_path::{Home, OwnLine};
use bw_core::path::ConflictPolicy;
use bw_core::paths::Endpoint;
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_engine::{Engine, EngineConfig, Listening, NoPolicy, StartError};

use self::stage::{NAME, Run, SENTINEL, SERVED, SIGNED, Scene, add, raw, user};

/// The marks a start reads (FEATURES F-3.4), each damaged to the sentinel.
const MARKS: &[&str] = &[
    "history.seen",
    "history.highest",
    "history.pending",
    "history.ageing",
    "history.read",
    "history.completions",
];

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

/// The hash an endpoint is named by: a pipe's `bitwire-<hash>`, or a
/// runtime socket's `rpc-<hash>.sock`.
fn hash_of(endpoint: &Endpoint) -> String {
    match endpoint {
        Endpoint::Pipe(name) => name.rsplit('-').next().expect("a hashed name").to_owned(),
        Endpoint::Socket(path) => {
            let name = path.file_stem().expect("a name").to_string_lossy();
            name.strip_prefix("rpc-").expect("a hashed name").to_owned()
        }
    }
}

/// An engine whose data folder is `data` and whose home is `home`, the
/// temporary folder itself, as a socket's path is short.
fn config_in(home: &Path, data: &Path, surroundings: &Surroundings) -> EngineConfig {
    let location = locate(surroundings, Some(data)).expect("a location");
    let mut config =
        EngineConfig::for_home(location, Home::new(Some(home.to_path_buf()))).with_policy(Arc::new(NoPolicy));
    config.download_dir = home.join("downloads");
    config
}

/// The lines an engine at `config` logs where it listens.
fn listening_lines(config: &EngineConfig) -> Vec<String> {
    vec![
        Listening::of(config).to_string(),
        format!("{config:?}"),
        format!("{:?}", config.roots()),
    ]
}

/// `refused` could not listen on the endpoint named by `hash`: stderr
/// names it in full, and neither its log forms nor `lines` do.
fn assert_unhashed(mut lines: Vec<String>, refused: &StartError, hash: &str, home: &Path) {
    assert!(matches!(refused, StartError::Io { .. }), "{refused:?}");
    let shown = refused.terminal().to_string();
    assert!(shown.contains(hash), "stderr names the endpoint in full: {shown}");
    lines.extend([refused.to_string(), format!("{refused:?}")]);
    assert_private(&lines, home);
    for line in &lines {
        assert!(!line.contains(hash), "a line names the endpoint's hash: {line}");
    }
}

/// A runtime socket is named by a hash of the data folder's path, so of
/// the home folder's (A-141). The engine listens on one, then cannot make
/// its folder: no log line names the hash, and stderr names it in full.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn no_log_line_names_the_endpoint_by_its_hash_of_the_home_folder() {
    let root = tempfile::tempdir().expect("a folder");
    let home = root.path().to_path_buf();
    let (data, run) = (home.join("data"), home.join("run"));
    let endpoint = bw_core::paths::runtime_socket(&data, &run);
    let hash = hash_of(&endpoint);
    let surroundings = Surroundings {
        listening: Some(endpoint),
        ..Surroundings::default()
    };
    let config = config_in(&home, &data, &surroundings);
    let engine = Engine::start(config.clone())
        .await
        .expect("an engine on its runtime socket");
    let lines = listening_lines(&config);
    engine.shutdown().await;
    std::fs::remove_dir_all(run.join("bitwire")).expect("the socket's folder");
    std::fs::write(run.join("bitwire"), "").expect("a file where the socket's folder goes");

    let refused = Engine::start(config)
        .await
        .err()
        .expect("no folder for the socket");

    assert_unhashed(lines, &refused, &hash, &home);
}

/// A pipe is named by a hash of the data folder's path, so of the home
/// folder's (A-141). One engine holds its pipe; a second, at another data
/// folder, is told to listen on it and cannot: no log line names the
/// hash, and stderr names it in full. Never run yet: no Windows guest
/// runs the tests (#285).
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn no_log_line_names_the_pipe_by_its_hash_of_the_home_folder() {
    let root = tempfile::tempdir().expect("a folder");
    let home = root.path().to_path_buf();
    let holder = config_in(&home, &home.join("data"), &Surroundings::default());
    let endpoint = holder.endpoint().clone();
    assert!(matches!(endpoint, Endpoint::Pipe(_)), "{endpoint:?}");
    let hash = hash_of(&endpoint);
    let held = Engine::start(holder.clone())
        .await
        .expect("an engine on its pipe");
    let surroundings = Surroundings {
        listening: Some(endpoint),
        ..Surroundings::default()
    };
    let second = config_in(&home, &home.join("other"), &surroundings);
    let lines = [listening_lines(&holder), listening_lines(&second)].concat();

    let refused = Engine::start(second).await.err().expect("the pipe is held");

    held.shutdown().await;
    assert_unhashed(lines, &refused, &hash, &home);
}
