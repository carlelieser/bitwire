//! The proxy password's store calls when the store or the database fails
//! (A-105): a store that hangs never holds a settings write, and each of
//! its calls ends at the 10 s deadline as unavailable; a commit that
//! fails on either side of a store call leaves the mark, the view and
//! the events agreeing with what is stored, and whatever the store may
//! still hold is never sent and is deleted later; a start whose delete
//! fails logs it once, not at every start after.

use std::sync::Arc;
use std::time::Duration;

use crate::proxy_password::{another, password, restarted, save, saved, settings_changes, stored, user};
use crate::support::faulty_state::FaultyState;
use crate::support::{Fixture, GatedProtocol, Setup, idle};
use bw_app::AppError;
use bw_core::api::settings::SettingsPatch;
use bw_core::ports::{FailureDetail, StatePort};
use bw_core::proxy::PasswordRemoved;
use bw_core::request::Secret;
use bw_testkit::fakes::MemoryState;
use serde_json::Value;
use tokio::time::Instant;

const MARK: &str = "proxy.password_mark";
const OWED_DELETE: &str =
    "a proxy password no longer sent is still in the credential store; its delete is retried";
const DEADLINE: Duration = Duration::from_secs(10);

fn host(name: &str) -> SettingsPatch {
    SettingsPatch {
        proxy_host: Some(Some(name.to_owned())),
        ..SettingsPatch::default()
    }
}

/// An engine whose commits go through a store that can refuse the mark.
async fn faulty() -> (Fixture, Arc<FaultyState>) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::refusing_setting(Arc::clone(&state), ""));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    (fixture, port)
}

async fn mark(fixture: &Fixture) -> Value {
    let text = fixture.state.setting(MARK).await.expect("read");
    serde_json::from_str(&text.expect("a mark")).expect("json")
}

#[tokio::test(start_paused = true)]
async fn a_store_that_hangs_never_holds_a_settings_write() {
    let fixture = saved().await;
    fixture.credentials.set_changes_held(true);
    let began = Instant::now();

    let moved = fixture.engine.patch_settings(&host("other.example")).await;
    idle().await;
    let unrelated = SettingsPatch {
        proxy_remote_dns: Some(false),
        ..SettingsPatch::default()
    };
    let after = fixture.engine.patch_settings(&unrelated).await;
    let reset = fixture
        .engine
        .reset_settings(Some(vec!["proxy.manual.user".to_owned()]))
        .await;

    assert!(
        began.elapsed() < DEADLINE,
        "no write waits on the delete in flight"
    );
    assert!(!moved.expect("moved").proxy.password_saved);
    assert!(!after.expect("unrelated").proxy.password_saved);
    assert_eq!(reset.expect("reset").proxy.user, None);
    tokio::time::sleep(4 * DEADLINE).await;
    assert_eq!(stored(&fixture), Some(password()), "a held store kept it");
    assert!(!fixture.engine.settings().proxy.password_saved);
}

#[tokio::test(start_paused = true)]
async fn a_store_call_that_hangs_ends_at_the_deadline_as_unavailable() {
    let fixture = saved().await;
    fixture.credentials.set_changes_held(true);
    let began = Instant::now();

    let cleared = fixture.engine.clear_proxy_password().await;
    let cleared_at = began.elapsed();
    let set = fixture.engine.set_proxy_password(&Secret::new(another())).await;

    assert_eq!(cleared_at, DEADLINE);
    assert_eq!(began.elapsed(), 2 * DEADLINE);
    for (refused, verb) in [(cleared.map(|_| ()), "delete"), (set.map(|_| ()), "save")] {
        let Err(AppError::Credentials(failure)) = refused else {
            panic!("not refused by the store: {refused:?}");
        };
        assert_eq!(failure.detail, Some(FailureDetail::CredentialsUnavailable));
        assert!(
            failure.message.contains(&format!("could not {verb}")),
            "{}",
            failure.message
        );
    }
    assert!(
        !fixture.engine.settings().proxy.password_saved,
        "a clear asked is never undone"
    );
}

#[tokio::test(start_paused = true)]
async fn a_store_that_refuses_a_save_keeps_the_saved_one_and_never_refuses_an_unset() {
    let fixture = saved().await;
    fixture.credentials.set_unavailable(true);

    let set = fixture.engine.set_proxy_password(&Secret::new(another())).await;
    let kept = fixture.engine.settings().proxy.password_saved;
    let unset = fixture.engine.patch_settings(&user(None)).await;
    idle().await;

    let Err(AppError::Credentials(failure)) = set else {
        panic!("not refused by the store: {set:?}");
    };
    assert_eq!(failure.detail, Some(FailureDetail::CredentialsUnavailable));
    assert!(failure.message.contains("could not save"), "{}", failure.message);
    assert!(!failure.message.contains(&another()), "{}", failure.message);
    assert!(kept, "the saved one stays saved");
    let view = unset.expect("an unset is never refused for the store");
    assert_eq!((view.proxy.user, view.proxy.password_saved), (None, false));
}

/// How many lines `fixture`'s engine logged that the start's delete failed.
fn owed_lines(fixture: &Fixture) -> usize {
    let mut warnings = fixture.engine.warnings();
    let lines = std::iter::from_fn(|| warnings.try_recv().ok());
    lines.filter(|line| line.as_str() == OWED_DELETE).count()
}

#[tokio::test(start_paused = true)]
async fn a_delete_that_fails_at_every_start_is_logged_by_the_first_alone() {
    let fixture = saved().await;
    fixture.credentials.set_unavailable(true);
    fixture
        .engine
        .patch_settings(&host("other.example"))
        .await
        .expect("moved");
    idle().await;

    let first = restarted(&fixture, Setup::default()).await;
    let second = restarted(&first, Setup::default()).await;

    assert_eq!((owed_lines(&first), owed_lines(&second)), (1, 0));
    assert_eq!(stored(&second), Some(password()), "still owed");
    assert!(!second.engine.settings().proxy.password_saved);
}

#[tokio::test(start_paused = true)]
async fn a_change_whose_commit_fails_changes_nothing_and_calls_no_store() {
    let (fixture, port) = faulty().await;
    save(&fixture).await;
    let (calls, changes) = (fixture.credentials.calls(), settings_changes(&fixture));
    port.refuse_writes_of(MARK, 0);

    let refused = fixture.engine.patch_settings(&host("other.example")).await;
    idle().await;

    assert!(matches!(refused, Err(AppError::State(_))), "{refused:?}");
    let view = fixture.engine.settings();
    assert_eq!((view.proxy.host, view.proxy.password_saved), (None, true));
    assert_eq!(fixture.credentials.calls(), calls);
    assert_eq!(settings_changes(&fixture), changes);
}

#[tokio::test(start_paused = true)]
async fn a_delete_whose_commit_then_fails_leaves_the_view_as_stored_and_is_finished_later() {
    let (fixture, port) = faulty().await;
    save(&fixture).await;
    port.refuse_writes_of(MARK, 1);

    fixture
        .engine
        .patch_settings(&host("other.example"))
        .await
        .expect("moved");
    let changes = settings_changes(&fixture);
    idle().await;

    assert_eq!(stored(&fixture), None, "the delete ran");
    let view = fixture.engine.settings();
    assert_eq!(
        (view.proxy.password_saved, view.proxy.password_removed),
        (false, None)
    );
    let stored_mark = mark(&fixture).await;
    assert_eq!(
        (&stored_mark["held"], &stored_mark["binding"]),
        (&Value::Bool(true), &Value::Null)
    );
    assert_eq!(
        settings_changes(&fixture),
        changes,
        "no event for a change not stored"
    );
    let again = restarted(&fixture, Setup::default()).await;
    let removed = again.engine.settings().proxy.password_removed;
    assert_eq!(removed, Some(PasswordRemoved::Write));
}

#[tokio::test(start_paused = true)]
async fn a_save_whose_commit_then_fails_is_refused_never_trusted_and_deleted_at_the_next_start() {
    let (fixture, port) = faulty().await;
    fixture
        .engine
        .patch_settings(&user(Some("person")))
        .await
        .expect("user");
    port.refuse_writes_of(MARK, 1);

    let refused = fixture.engine.set_proxy_password(&Secret::new(password())).await;

    assert!(matches!(refused, Err(AppError::State(_))), "{refused:?}");
    assert_eq!(stored(&fixture), Some(password()), "the store took it");
    assert!(!fixture.engine.settings().proxy.password_saved, "never trusted");
    let sent = fixture.engine.proxy_password_to_send().await;
    assert!(sent.is_err(), "never sent");
    let again = restarted(&fixture, Setup::default()).await;
    assert_eq!(stored(&again), None);
}
