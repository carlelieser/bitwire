//! What the engine hands its host to log (`Engine::warnings()`, which
//! `bitwired` writes to stderr as it is) names a job by its id and an
//! error by its kind, never a stored value, an error's text, or a job's
//! path (FEATURES F-7.3). Each failure the engine logs is forced here with
//! the sentinel in the error's text and the job's path, and every line is
//! scanned for it; so is the manual proxy's user and password.

use std::sync::Arc;

use bw_app::AddJob;
use bw_core::api::settings::SettingsPatch;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{StatePort, StateWrite};
use bw_core::request::Secret;
use bw_core::response::ProbeResponse;
use bw_core::retention::Retention;
use bw_testkit::fakes::MemoryState;
use tokio::sync::broadcast;
use tokio::time::sleep;

use crate::support::faulty_state::FaultyState;
use crate::support::gated_state::GatedState;
use crate::support::history::{Begin, History, PAUSE};
use crate::support::idle::{GRACE, IdleWait, idle_settings};
use crate::support::owed::{owe_trash, start_again};
use crate::support::{Fixture, GatedProtocol, SENTINEL, Setup, URL, folder, idle, within};

/// Every line `warnings` holds now.
fn drained(warnings: &mut broadcast::Receiver<String>) -> Vec<String> {
    std::iter::from_fn(|| warnings.try_recv().ok()).collect()
}

fn assert_private(lines: &[String]) {
    assert!(!lines.is_empty(), "nothing was logged");
    for line in lines {
        assert!(!line.contains(SENTINEL), "a line leaks: {line}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_corrupt_last_response_is_logged_by_its_job_and_kind() {
    let read = within(async {
        let state = Arc::new(MemoryState::default());
        let port = Arc::new(FaultyState::corrupting_last_responses(Arc::clone(&state)));
        let setup = Setup {
            state: Arc::clone(&state),
            ..Setup::default()
        };
        let protocol = GatedProtocol::open();
        protocol.answer_with(ProbeResponse::capture(
            206,
            [("content-type", &b"text/plain"[..])],
        ));
        let fixture = Fixture::start_over(setup, protocol, port).await;
        let add = AddJob {
            input: Locator::parse(URL).expect("fixture URL"),
            directory: None,
            queue: None,
        };
        let id = fixture.engine.add(add).await.expect("add").id;
        fixture.wait_for_state(id, State::Complete).await;
        let mut warnings = fixture.engine.warnings();

        fixture.engine.last_response(id).await.expect("read");

        let lines = drained(&mut warnings);
        assert_private(&lines);
        assert!(
            lines.iter().any(|line| line.contains(&id.to_string())),
            "{lines:?}"
        );
    });
    read.await.expect("the read ends in paused time");
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_of_the_idle_wait_is_logged_by_its_kind() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        settings: idle_settings(),
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let wait = IdleWait::start(&fixture.engine, 1);
    sleep(GRACE).await;
    let mut warnings = fixture.engine.warnings();
    port.fail_next_queues_reads(1);
    wait.clients.send_replace(0);

    wait.ended_at().await;

    assert_private(&drained(&mut warnings));
}

#[tokio::test(start_paused = true)]
async fn a_history_removal_that_fails_is_logged_by_its_job_and_kind() {
    let (history, gated) = History::gated(Retention::Forever).await;
    let stuck = history.complete(42).await;
    gated.refuse_batches_with(move |write| matches!(write, StateWrite::DeleteJob(id) if *id == stuck));
    history.clock.advance(PAUSE);
    let at = history.clock.elapsed();

    history.patch("30d").await;
    history.finished_pass(at).await;

    let lines = history.warnings();
    assert_private(&lines);
    assert!(
        lines.iter().any(|line| line.contains(&stuck.to_string())),
        "{lines:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn owed_work_in_a_folder_the_disk_cannot_read_names_no_folder() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let file = folder().join(SENTINEL).join(format!("{SENTINEL}.bin"));
    fixture.storage.put_file(&file, b"stuck");
    owe_trash(&fixture, 1, file).await;
    fixture.storage.fail_next("name_folding");
    let again = start_again(&fixture).await;

    let mut warnings = again.engine.warnings();

    assert_private(&drained(&mut warnings));
}

/// A mark the store holds damaged is named in the log by its key, never
/// by the text it holds (A-123), whatever the mark.
#[tokio::test(start_paused = true)]
async fn a_damaged_mark_is_logged_by_its_key_never_its_text() {
    let keys = [
        "history.highest",
        "history.pending",
        "history.ageing",
        "history.read",
        "history.completions",
    ];
    let setup = Setup::default();
    let damaged = keys.map(|key| StateWrite::PutSetting {
        key: key.to_owned(),
        value: SENTINEL.to_owned(),
    });
    setup.state.commit(damaged.to_vec()).await.expect("damaged");

    let history = History::begin(Begin {
        setup,
        seen: Some(SENTINEL.to_owned()),
        ..Begin::new(Retention::Days(30))
    })
    .await;

    let lines = history.warnings();
    assert_private(&lines);
    for key in keys.into_iter().chain(["history.seen"]) {
        assert!(
            lines.iter().any(|line| line.starts_with(key)),
            "{key} in {lines:?}"
        );
    }
}

/// The manual proxy's user and password (A-105 A2) reach no line, and the
/// password no view, row or refusal, whether the store takes it, refuses
/// it, or cannot be read as the engine starts again.
#[tokio::test(start_paused = true)]
async fn the_proxy_user_and_password_reach_no_line_and_the_password_no_view_or_row() {
    let password = Secret::new(format!("{SENTINEL}-password"));
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let mut first = fixture.engine.warnings();
    let user = SettingsPatch {
        proxy_user: Some(Some(format!("{SENTINEL}-user"))),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&user).await.expect("user");
    fixture.engine.set_proxy_password(&password).await.expect("saved");
    fixture.credentials.set_unavailable(true);
    let refused = fixture.engine.set_proxy_password(&password).await;
    let moved = SettingsPatch {
        proxy_host: Some(Some(format!("{SENTINEL}.example"))),
        ..SettingsPatch::default()
    };
    fixture
        .engine
        .patch_settings(&moved)
        .await
        .expect("a delete owed");
    idle().await;
    let setup = Setup {
        state: fixture.state.clone(),
        credentials: fixture.credentials.clone(),
        ..Setup::default()
    };

    let again = Fixture::start_with(setup, GatedProtocol::open()).await;
    idle().await;

    let lines = [drained(&mut first), drained(&mut again.engine.warnings())].concat();
    assert_private(&lines);
    let refused = refused.expect_err("the store refuses").to_string();
    assert!(!refused.contains(SENTINEL), "{refused}");
    for engine in [&fixture.engine, &again.engine] {
        let view = serde_json::to_string(&engine.settings()).expect("view");
        assert!(!view.contains(password.expose()), "{view}");
    }
    assert!(!format!("{:?}", fixture.state).contains(password.expose()));
}
