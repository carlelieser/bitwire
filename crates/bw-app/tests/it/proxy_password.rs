//! The manual proxy's password (A-105 A2): kept in the credential store,
//! replaced and deleted there, shown only as `passwordSaved`; refused
//! empty, too long, or with no user; deleted when the user is unset, by a
//! patch, a reset, or a start that finds no user; a store that refuses
//! refuses the write and reads as none saved.

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, idle};
use bw_app::AppError;
use bw_core::api::settings::SettingsPatch;
use bw_core::ports::{DomainEvent, FailureDetail, StatePort, StateWrite};
use bw_core::request::Secret;
use bw_testkit::fakes::MemoryCredentials;

const PASSWORD: &str = "pr0xy-pa55";
const REFERENCE: &str = "proxy.manual";

fn user(name: Option<&str>) -> SettingsPatch {
    SettingsPatch {
        proxy_user: Some(name.map(str::to_owned)),
        ..SettingsPatch::default()
    }
}

/// An engine whose proxy user is set and whose password is saved.
async fn saved() -> Fixture {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture
        .engine
        .patch_settings(&user(Some("person")))
        .await
        .expect("user");
    fixture
        .engine
        .set_proxy_password(&Secret::new(PASSWORD))
        .await
        .expect("saved");
    fixture
}

fn stored(fixture: &Fixture) -> Option<String> {
    let secret = fixture.credentials.secret(REFERENCE);
    secret.map(|secret| secret.expose().to_owned())
}

fn refusal(refused: Result<impl std::fmt::Debug, AppError>) -> String {
    match refused {
        Err(AppError::InvalidInput(reason)) => reason,
        other => panic!("not refused as invalid input: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_password_is_kept_in_the_store_and_shown_only_as_saved() {
    let fixture = saved().await;
    let saved_view = fixture.engine.settings();

    let replaced = fixture.engine.set_proxy_password(&Secret::new("an0ther")).await;

    assert!(saved_view.proxy.password_saved);
    let shown = serde_json::to_string(&saved_view).expect("view");
    assert!(shown.contains("\"proxy.manual.passwordSaved\":true"), "{shown}");
    assert!(!shown.contains(PASSWORD), "{shown}");
    assert!(replaced.expect("replaced").proxy.password_saved);
    assert_eq!(stored(&fixture).as_deref(), Some("an0ther"));
    assert!(!format!("{:?}", fixture.state).contains(PASSWORD));
    let changes = fixture.events.events();
    let settings_changes = changes
        .iter()
        .filter(|event| **event == DomainEvent::SettingsChanged);
    assert_eq!(settings_changes.count(), 3, "the user and each password");
}

#[tokio::test(start_paused = true)]
async fn a_cleared_password_is_gone_and_clearing_none_is_no_failure() {
    let fixture = saved().await;

    let cleared = fixture.engine.clear_proxy_password().await.expect("cleared");
    let again = fixture.engine.clear_proxy_password().await;

    assert!(!cleared.proxy.password_saved);
    assert_eq!(stored(&fixture), None);
    assert!(!again.expect("nothing to clear").proxy.password_saved);
}

#[tokio::test(start_paused = true)]
async fn a_password_without_a_user_empty_or_too_long_is_refused_without_its_text() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let long = "p".repeat(1025);

    let without_user = refusal(fixture.engine.set_proxy_password(&Secret::new(PASSWORD)).await);
    fixture
        .engine
        .patch_settings(&user(Some("person")))
        .await
        .expect("user");
    let empty = refusal(fixture.engine.set_proxy_password(&Secret::new("")).await);
    let too_long = refusal(
        fixture
            .engine
            .set_proxy_password(&Secret::new(long.as_str()))
            .await,
    );
    let longest = fixture
        .engine
        .set_proxy_password(&Secret::new("p".repeat(1024)))
        .await;

    assert_eq!(without_user, "proxy.manual.user is not set");
    assert_eq!(empty, "password is empty");
    assert_eq!(too_long, "password may hold at most 1024 bytes");
    assert!(longest.expect("1,024 bytes are taken").proxy.password_saved);
    assert_eq!(stored(&fixture).map(|password| password.len()), Some(1024));
}

#[tokio::test(start_paused = true)]
async fn unsetting_the_user_deletes_the_password_in_the_same_change() {
    let patched = saved().await;
    let reset = saved().await;

    let after_patch = patched.engine.patch_settings(&user(None)).await.expect("unset");
    let after_reset = reset
        .engine
        .reset_settings(Some(vec!["proxy.manual.user".to_owned()]))
        .await
        .expect("reset");

    for (fixture, view) in [(&patched, after_patch), (&reset, after_reset)] {
        assert_eq!(stored(fixture), None);
        assert!(!view.proxy.password_saved);
        assert!(!fixture.engine.settings().proxy.password_saved);
        let last = fixture.events.events().last().cloned();
        assert_eq!(last, Some(DomainEvent::SettingsChanged));
    }
}

#[tokio::test(start_paused = true)]
async fn a_store_that_refuses_refuses_the_write_and_keeps_the_user() {
    let fixture = saved().await;
    fixture.credentials.set_unavailable(true);

    let set = fixture.engine.set_proxy_password(&Secret::new("an0ther")).await;
    let unset = fixture.engine.patch_settings(&user(None)).await;

    for refused in [set.map(|_| ()), unset.map(|_| ())] {
        let Err(AppError::Credentials(failure)) = refused else {
            panic!("not refused by the store: {refused:?}");
        };
        assert_eq!(failure.detail, Some(FailureDetail::CredentialsUnavailable));
        assert!(!failure.message.contains("an0ther"), "{}", failure.message);
    }
    let view = fixture.engine.settings();
    assert_eq!(view.proxy.user.as_deref(), Some("person"));
    assert!(view.proxy.password_saved);
}

/// An engine that starts with `credentials`, its user stored as `user`.
async fn start_with(credentials: Arc<MemoryCredentials>, user: Option<&str>) -> Fixture {
    let setup = Setup {
        credentials,
        ..Setup::default()
    };
    if let Some(user) = user {
        let write = StateWrite::PutSetting {
            key: "proxy.manual.user".to_owned(),
            value: format!("\"{user}\""),
        };
        setup.state.commit(vec![write]).await.expect("stored user");
    }
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    idle().await;
    fixture
}

#[tokio::test(start_paused = true)]
async fn a_start_learns_a_saved_password_and_says_so() {
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.put(REFERENCE, PASSWORD);

    let fixture = start_with(credentials, Some("person")).await;

    assert!(fixture.engine.settings().proxy.password_saved);
    assert!(fixture.events.events().contains(&DomainEvent::SettingsChanged));
    assert_eq!(stored(&fixture).as_deref(), Some(PASSWORD));
}

#[tokio::test(start_paused = true)]
async fn a_start_without_a_user_deletes_the_password() {
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.put(REFERENCE, PASSWORD);

    let fixture = start_with(credentials, None).await;

    assert_eq!(stored(&fixture), None);
    assert!(!fixture.engine.settings().proxy.password_saved);
}

#[tokio::test(start_paused = true)]
async fn a_start_on_a_locked_store_reads_none_saved_and_logs_a_line() {
    let credentials = Arc::new(MemoryCredentials::default());
    credentials.put(REFERENCE, PASSWORD);
    credentials.set_unavailable(true);

    let fixture = start_with(credentials, Some("person")).await;

    assert!(!fixture.engine.settings().proxy.password_saved);
    let mut warnings = fixture.engine.warnings();
    let lines: Vec<String> = std::iter::from_fn(|| warnings.try_recv().ok()).collect();
    let line = "the proxy password could not be checked in the credential store";
    assert_eq!(lines, [line]);
}
