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
//! made. The engine's diagnostics report, made over that damage with
//! every setting that holds a person's text set to the sentinel, holds
//! neither the sentinel nor the home folder either. A download through a
//! manual proxy is refused by it, with the proxy's user and password
//! saved, which no file of the store holds.

mod endpoint;
mod policy;
mod settings;
mod stage;

use std::path::Path;

use bw_app::{AppError, NewJob};
use bw_core::api::settings::SettingsPatch;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::path::ConflictPolicy;
use bw_core::proxy::ProxyMode;
use bw_core::request::{Credentials, Login, RequestContext, Secret};
use bw_store_sqlite::latest_schema;
use bw_testkit::server::{FakeProxy, ProxyAnswer, ProxyProtocol};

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

/// The password the refused sign-in sends, which no line may hold (A-164).
const PASSWORD: &str = "n33dle-pa55word";

/// Fails the test on a line holding the sentinel, the password, or any
/// form of `home`.
fn assert_private(lines: &[String], home: &Path) {
    let canonical = home.canonicalize().expect("home");
    let homes = [home, canonical.as_path()].map(|home| home.to_string_lossy().to_lowercase());
    for line in lines {
        let line = line.to_lowercase();
        assert!(!line.contains(SENTINEL), "a line leaks: {line}");
        assert!(!line.contains(PASSWORD), "a line leaks the password: {line}");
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
        password: Secret::new(PASSWORD),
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
/// damaged host are read. Gives its lines, the log read's failure text,
/// and its diagnostics report.
async fn over_the_damage(scene: &Scene, answered: JobId) -> (Vec<String>, Option<String>, String) {
    let run = Run::start(&scene.data, &scene.folder).await;
    let response = run.engine.last_response(answered).await.expect("read");
    assert_eq!(response, None, "an unreadable last response reads as none");
    let unread = run.engine.job_and_log(answered, None).await.err();
    // An add the damage refuses is a refusal, not a line.
    if let Ok(again) = run.engine.add(add(&scene.link(SERVED), None)).await {
        run.ended(again.id).await;
    }
    let report = run.engine.diagnostics("0.0.0".to_owned(), latest_schema()).await;
    let report = serde_json::to_string(&report.expect("a report")).expect("serializes");
    (
        run.stopped().await,
        unread.map(|error| ToString::to_string(&error)),
        report,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_of_a_job_or_the_home_folder_reaches_the_log() {
    let scene = Scene::new().await;
    let first = Run::start(&scene.data, &scene.folder).await;
    let answered = leaky_jobs(&first, &scene).await;
    refusals(&first, &scene).await;
    settings::set_to_the_sentinel(&first.engine, &scene).await;
    refuse_settings_writes(&scene);
    let first_lines = first.stopped().await;
    let job = answered.to_string();
    damage(&scene, &job);

    let (second_lines, unread, report) = over_the_damage(&scene, answered).await;

    let lines = [first_lines, second_lines].concat();
    assert_private(&lines, &scene.home);
    assert_private(std::slice::from_ref(&report), &scene.home);
    for key in settings::CHANGED {
        assert!(
            report.contains(&format!("\"{key}\"")),
            "{key} is not listed: {report}"
        );
    }
    assert!(
        report.contains("history."),
        "no warning is in the report: {report}"
    );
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

/// The manual proxy at `proxy`, with the sentinel user.
fn manual(proxy: &FakeProxy) -> SettingsPatch {
    SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        proxy_host: Some(Some("127.0.0.1".to_owned())),
        proxy_port: Some(Some(proxy.address().port())),
        proxy_user: Some(Some(user())),
        ..SettingsPatch::default()
    }
}

/// Fails the test on a file in `data`, or in a folder under it, that
/// holds `secret`.
fn assert_unstored(data: &Path, secret: &str) {
    for entry in std::fs::read_dir(data).expect("data folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            assert_unstored(&path, secret);
            continue;
        }
        let bytes = std::fs::read(&path).expect("a file of the store");
        let holds = bytes
            .windows(secret.len())
            .any(|window| window == secret.as_bytes());
        assert!(!holds, "{} holds the proxy password", path.display());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_proxied_refusal_and_the_proxy_password_reach_no_line_or_file() {
    let scene = Scene::new().await;
    let unused = "127.0.0.1:9".parse().expect("an address");
    let proxy = FakeProxy::start(ProxyProtocol::Http, unused, ProxyAnswer::Status(407)).await;
    let run = Run::start(&scene.data, &scene.folder).await;
    let password = Secret::new(format!("{SENTINEL}-proxy-password"));
    run.engine
        .patch_settings(&manual(&proxy))
        .await
        .expect("manual proxy");
    run.engine.set_proxy_password(&password).await.expect("saved");
    let link = format!("https://{SENTINEL}.example/{SENTINEL}/{SENTINEL}.bin");

    let refused = run.engine.add(add(&link, None)).await.expect("add").id;
    let ended = run.ended(refused).await;
    let lines = run.stopped().await;

    assert!(matches!(ended, State::Failed(_)), "{ended:?}");
    assert_private(&lines, &scene.home);
    assert_unstored(&scene.data, password.expose());
}
