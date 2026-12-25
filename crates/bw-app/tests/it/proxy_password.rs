//! The manual proxy's password (A-105): kept in the credential store under
//! the instance's own name, replaced and deleted there, shown only as
//! `passwordSaved`; refused empty, too long, or with no user, each with
//! its typed refusal. An engine that never saved one never calls the
//! store, at a start, a write, or a clear; one that did reads only its
//! mark at a start.

use crate::support::{Fixture, GatedProtocol, Setup, idle};
use bw_app::{AppError, PasswordRefusal};
use bw_core::api::settings::SettingsPatch;
use bw_core::ports::DomainEvent;
use bw_core::request::Secret;
use bw_testkit::fakes::TEST_INSTANCE;

/// A made-up value, formed at run time so that no line reads as a password.
pub fn password() -> String {
    ["TEST_ONLY", "first"].join("_")
}

/// A second made-up value, saved in place of the first.
pub fn another() -> String {
    ["TEST_ONLY", "second"].join("_")
}

pub fn reference() -> String {
    format!("proxy.manual:{TEST_INSTANCE}")
}

pub fn user(name: Option<&str>) -> SettingsPatch {
    SettingsPatch {
        proxy_user: Some(name.map(str::to_owned)),
        ..SettingsPatch::default()
    }
}

/// An engine whose proxy user is set and whose password is saved.
pub async fn saved() -> Fixture {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    save(&fixture).await;
    fixture
}

/// Sets the user and saves the password, then lets the work the start and
/// the write spawned end.
pub async fn save(fixture: &Fixture) {
    let engine = &fixture.engine;
    engine.patch_settings(&user(Some("person"))).await.expect("user");
    engine
        .set_proxy_password(&Secret::new(password()))
        .await
        .expect("saved");
    idle().await;
}

pub fn stored(fixture: &Fixture) -> Option<String> {
    let secret = fixture.credentials.secret(&reference());
    secret.map(|secret| secret.expose().to_owned())
}

/// The same store and keychain, started again under `setup`'s layers.
pub async fn restarted(fixture: &Fixture, setup: Setup) -> Fixture {
    let setup = Setup {
        state: fixture.state.clone(),
        credentials: fixture.credentials.clone(),
        ..setup
    };
    let again = Fixture::start_with(setup, GatedProtocol::open()).await;
    idle().await;
    again
}

pub fn settings_changes(fixture: &Fixture) -> usize {
    let events = fixture.events.events();
    events
        .iter()
        .filter(|event| **event == DomainEvent::SettingsChanged)
        .count()
}

#[tokio::test(start_paused = true)]
async fn a_password_is_kept_under_the_instance_and_shown_only_as_saved() {
    let fixture = saved().await;
    let saved_view = fixture.engine.settings();

    let replaced = fixture.engine.set_proxy_password(&Secret::new(another())).await;

    assert!(saved_view.proxy.password_saved);
    let shown = serde_json::to_string(&saved_view).expect("view");
    assert!(shown.contains("\"proxy.manual.passwordSaved\":true"), "{shown}");
    assert!(
        !shown.contains("proxy.passwordRemoved"),
        "absent with no fact: {shown}"
    );
    assert!(!shown.contains(&password()), "{shown}");
    assert!(replaced.expect("replaced").proxy.password_saved);
    assert_eq!(fixture.credentials.names(), [reference()]);
    assert_eq!(stored(&fixture), Some(another()));
    assert!(!format!("{:?}", fixture.state).contains(&password()));
    assert_eq!(settings_changes(&fixture), 3, "the user and each password");
}

#[tokio::test(start_paused = true)]
async fn a_cleared_password_is_gone_and_said_so_and_clearing_none_calls_no_store() {
    let fixture = saved().await;
    let before = settings_changes(&fixture);

    let cleared = fixture.engine.clear_proxy_password().await.expect("cleared");
    let after_clear = settings_changes(&fixture);
    let calls = fixture.credentials.calls();
    let again = fixture.engine.clear_proxy_password().await;

    assert!(!cleared.proxy.password_saved);
    assert_eq!(stored(&fixture), None);
    assert!(after_clear > before, "the clear says it changed the settings");
    assert!(!again.expect("nothing to clear").proxy.password_saved);
    assert_eq!(fixture.credentials.calls(), calls, "nothing held, nothing called");
    assert_eq!(cleared.proxy.password_removed, None);
}

fn refusal(refused: Result<impl std::fmt::Debug, AppError>) -> (PasswordRefusal, String) {
    match refused {
        Err(error @ AppError::Password(refusal)) => (refusal, error.to_string()),
        other => panic!("not refused as a password: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_password_without_a_user_empty_or_too_long_is_refused_by_its_rule() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let engine = &fixture.engine;

    let without_user = refusal(engine.set_proxy_password(&Secret::new(password())).await);
    engine.patch_settings(&user(Some("person"))).await.expect("user");
    let empty = refusal(engine.set_proxy_password(&Secret::new("")).await);
    let too_long = refusal(engine.set_proxy_password(&Secret::new("p".repeat(1025))).await);
    let longest = engine.set_proxy_password(&Secret::new("p".repeat(1024))).await;

    let no_user = "proxy.manual.user is not set".to_owned();
    assert_eq!(without_user, (PasswordRefusal::UserNotSet, no_user));
    assert_eq!(empty, (PasswordRefusal::Empty, "password is empty".to_owned()));
    let bound = "password may hold at most 1024 bytes".to_owned();
    assert_eq!(too_long, (PasswordRefusal::TooLong, bound));
    assert!(longest.expect("1,024 bytes are taken").proxy.password_saved);
    assert_eq!(stored(&fixture).map(|password| password.len()), Some(1024));
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_never_saved_a_password_never_calls_the_store() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let engine = &fixture.engine;
    let unrelated = SettingsPatch {
        proxy_remote_dns: Some(false),
        ..SettingsPatch::default()
    };

    engine.patch_settings(&user(Some("person"))).await.expect("user");
    engine.patch_settings(&unrelated).await.expect("unrelated");
    engine.patch_settings(&user(None)).await.expect("unset");
    engine.reset_settings(None).await.expect("reset");
    engine.clear_proxy_password().await.expect("nothing to clear");
    fixture.credentials.set_unavailable(true);
    engine.patch_settings(&user(Some("person"))).await.expect("user");
    engine
        .patch_settings(&user(None))
        .await
        .expect("unset with the store locked");
    idle().await;
    let again = restarted(&fixture, Setup::default()).await;

    assert_eq!(fixture.credentials.calls(), 0);
    assert!(!again.engine.settings().proxy.password_saved);
    assert!(
        again.engine.warnings().try_recv().is_err(),
        "no line about the store"
    );
}

#[tokio::test(start_paused = true)]
async fn a_start_reads_the_mark_and_never_the_store() {
    let fixture = saved().await;
    let calls = fixture.credentials.calls();

    let again = restarted(&fixture, Setup::default()).await;

    assert!(again.engine.settings().proxy.password_saved);
    assert_eq!(fixture.credentials.calls(), calls, "no store call at the start");
    let sent = again
        .engine
        .proxy_password_to_send()
        .await
        .expect("read at its need");
    assert_eq!(sent.expose(), password());
}
