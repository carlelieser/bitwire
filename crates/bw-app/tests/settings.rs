mod support;

use std::sync::Arc;

use bw_app::{AddJob, AppError, Settings};
use bw_core::api::settings::{RemoteChange, SettingsPatch, UpdateChannel};
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{DomainEvent, Preallocate, StatePort, StateWrite};
use bw_testkit::fakes::{MemoryState, MemoryStorage};
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder};

fn patch() -> SettingsPatch {
    SettingsPatch::default()
}

#[tokio::test]
async fn the_settings_in_effect_read_back_by_their_keys() {
    let setup = Setup {
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    let view = fixture.engine.settings();

    let json = serde_json::to_value(&view).expect("serialize");
    assert_eq!(json["connections.per_job"], 8);
    assert_eq!(json["connections.min_segment"], "1MiB");
    assert_eq!(json["retry.max_attempts"], 10);
    assert_eq!(json["retry.base"], "1s");
    assert_eq!(json["retry.cap"], "5m");
    assert_eq!(json["resume.on_remote_change"], "restart");
    assert_eq!(json["storage.preallocate"], "auto");
    assert_eq!(json["update.check"], true);
    assert_eq!(json["update.channel"], "stable");
    assert_eq!(json["storage.default_dir"], folder().display().to_string());
}

#[tokio::test]
async fn a_patch_changes_only_its_keys_and_outlives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let change = SettingsPatch {
        connections_per_job: Some(4),
        min_segment: Some("4MiB".to_owned()),
        preallocate: Some(Preallocate::None),
        on_remote_change: Some(RemoteChange::Trust),
        update_check: Some(false),
        update_channel: Some(UpdateChannel::Beta),
        ..patch()
    };

    let view = fixture.engine.patch_settings(&change).await.expect("patch");

    assert_eq!(view.connections_per_job, 4);
    assert_eq!(view.min_segment, "4MiB");
    assert_eq!(view.preallocate, Preallocate::None);
    assert_eq!(view.on_remote_change, RemoteChange::Trust);
    assert!(!view.update_check);
    assert_eq!(view.update_channel, UpdateChannel::Beta);
    assert_eq!(
        view.max_attempts, 10,
        "keys the patch leaves out keep their value"
    );
    assert_eq!(fixture.engine.settings(), view);
    assert!(fixture.events.events().contains(&DomainEvent::SettingsChanged));
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(restarted.engine.settings(), view);
}

#[tokio::test]
async fn one_invalid_value_leaves_every_setting_as_it_was() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let before = fixture.engine.settings();
    let refused = [
        SettingsPatch {
            connections_per_job: Some(4),
            min_segment: Some("1 TB".to_owned()),
            ..patch()
        },
        SettingsPatch {
            connections_per_job: Some(33),
            ..patch()
        },
        SettingsPatch {
            retry_base: Some("10m".to_owned()),
            ..patch()
        },
        SettingsPatch {
            default_dir: Some("relative/folder".to_owned()),
            ..patch()
        },
    ];

    for change in refused {
        let result = fixture.engine.patch_settings(&change).await;
        assert!(
            matches!(result, Err(AppError::InvalidInput(_))),
            "{change:?} gave {result:?}"
        );
    }

    assert_eq!(fixture.engine.settings(), before);
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
    assert!(!fixture.events.events().contains(&DomainEvent::SettingsChanged));
}

#[tokio::test]
async fn a_stored_value_this_build_refuses_falls_back_to_the_default() {
    let state = Arc::new(MemoryState::default());
    let stored = |key: &str, value: &str| StateWrite::PutSetting {
        key: key.to_owned(),
        value: value.to_owned(),
    };
    state
        .commit(vec![
            stored("connections.per_job", "999"),
            stored("retry.max_attempts", "\"many\""),
            stored("retry.cap", "\"10m\""),
        ])
        .await
        .expect("store");

    let fixture = Fixture::start_on(state, GatedProtocol::open()).await;

    let view = fixture.engine.settings();
    assert_eq!(view.connections_per_job, 8);
    assert_eq!(view.max_attempts, 10);
    assert_eq!(view.retry_cap, "10m", "the valid stored value still applies");
}

#[tokio::test]
async fn a_changed_connection_count_applies_to_the_next_download() {
    let setup = Setup {
        settings: Settings {
            min_segment: BLOCK,
            ..support::settings()
        },
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let one = SettingsPatch {
        connections_per_job: Some(1),
        ..patch()
    };
    fixture.engine.patch_settings(&one).await.expect("patch");

    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = fixture.engine.add(add).await.expect("add");
    fixture.wait_for_state(job.id, State::Complete).await;

    assert_eq!(
        fixture.protocol.opens(),
        vec![0..4 * BLOCK],
        "one connection takes the whole file"
    );
}

#[tokio::test]
async fn a_new_default_folder_leaves_jobs_already_added_where_they_are() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = fixture.engine.add(add).await.expect("add");
    fixture.wait_for(job.id, |job| job.completed_bytes == BLOCK).await;

    let elsewhere = folder().join("elsewhere");
    let moved = SettingsPatch {
        default_dir: Some(elsewhere.display().to_string()),
        ..patch()
    };
    fixture.engine.pause(job.id).await.expect("pause");
    fixture.engine.patch_settings(&moved).await.expect("patch");
    fixture.protocol.release();
    fixture.engine.resume(job.id).await.expect("resume");
    fixture.wait_for_state(job.id, State::Complete).await;

    assert!(fixture.storage.file(&folder().join("file.bin")).is_some());
    assert!(fixture.storage.file(&elsewhere.join("file.bin")).is_none());
}

async fn refused_folder(storage: MemoryStorage, name: &str) -> (Fixture, String) {
    let setup = Setup {
        storage: Arc::new(storage),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let change = SettingsPatch {
        default_dir: Some(folder().join(name).display().to_string()),
        ..patch()
    };

    let result = fixture.engine.patch_settings(&change).await;

    let Err(AppError::InvalidInput(reason)) = result else {
        panic!("{name} gave {result:?}");
    };
    (fixture, reason)
}

#[tokio::test]
async fn a_download_folder_that_does_not_exist_is_refused() {
    let storage = MemoryStorage::default().with_folder(folder());

    let (fixture, reason) = refused_folder(storage, "missing").await;

    assert!(reason.contains("storage.default_dir"), "{reason}");
    assert!(reason.contains("existing folder"), "{reason}");
    assert_eq!(
        fixture.engine.settings().default_dir,
        folder().display().to_string()
    );
}

#[tokio::test]
async fn a_download_folder_that_cannot_be_written_is_refused() {
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_read_only_folder(folder().join("locked"));

    let (fixture, reason) = refused_folder(storage, "locked").await;

    assert!(reason.contains("not writable"), "{reason}");
    assert!(!fixture.events.events().contains(&DomainEvent::SettingsChanged));
}

/// An engine started with `Settings::new`, then changed in three keys.
async fn changed() -> (Arc<MemoryState>, Fixture) {
    let state = Arc::new(MemoryState::default());
    let setup = Setup {
        state: Arc::clone(&state),
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;
    let change = SettingsPatch {
        connections_per_job: Some(4),
        min_segment: Some("4MiB".to_owned()),
        max_attempts: Some(3),
        retry_base: Some("2s".to_owned()),
        retry_cap: Some("4s".to_owned()),
        on_remote_change: Some(RemoteChange::Fail),
        preallocate: Some(Preallocate::Full),
        default_dir: Some(folder().join("elsewhere").display().to_string()),
        update_check: Some(false),
        update_channel: Some(UpdateChannel::Beta),
    };
    fixture.engine.patch_settings(&change).await.expect("patch");
    (state, fixture)
}

#[tokio::test]
async fn a_reset_forgets_the_stored_values_of_its_keys() {
    let (state, fixture) = changed().await;
    let before = fixture.engine.settings();

    let keys = vec!["connections.per_job".to_owned()];
    let view = fixture.engine.reset_settings(Some(keys)).await.expect("reset");

    assert_eq!(view.connections_per_job, 8);
    assert_eq!(view.min_segment, before.min_segment, "other keys stay");
    assert_eq!(fixture.engine.settings(), view);
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
}

#[tokio::test]
async fn a_reset_without_keys_puts_every_setting_back() {
    let (state, fixture) = changed().await;

    let view = fixture.engine.reset_settings(None).await.expect("reset");

    let fresh = Setup {
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let defaults = Fixture::start_with(fresh, GatedProtocol::open()).await;
    assert_eq!(view, defaults.engine.settings());
    drop(fixture);
    let setup = Setup {
        state,
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let restarted = Fixture::start_with(setup, GatedProtocol::open()).await;
    assert_eq!(restarted.engine.settings(), view);
}

#[tokio::test]
async fn a_refused_reset_changes_nothing() {
    let (_, fixture) = changed().await;
    let cap = SettingsPatch {
        retry_base: Some("10m".to_owned()),
        retry_cap: Some("20m".to_owned()),
        ..patch()
    };
    let before = fixture.engine.patch_settings(&cap).await.expect("patch");

    for key in ["no.such_key", "retry.cap"] {
        let keys = vec!["connections.per_job".to_owned(), key.to_owned()];
        let refused = fixture.engine.reset_settings(Some(keys)).await;
        assert!(matches!(refused, Err(AppError::InvalidInput(_))), "{key}");
    }

    assert_eq!(fixture.engine.settings(), before);
}
