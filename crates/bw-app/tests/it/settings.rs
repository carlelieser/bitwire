use crate::support;

use std::sync::Arc;

use crate::support::{BLOCK, Fixture, GatedProtocol, Setup, URL, folder};
use bw_app::{AddJob, AppError, FolderRefusal, Settings};
use bw_core::api::capture::{CaptureDialog, SiteRule, SiteRuleView};
use bw_core::api::settings::{RemoteChange, SettingsPatch, UpdateChannel};
use bw_core::folder_rule::FolderRule;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::ports::{DomainEvent, Preallocate, StatePort, StateWrite};
use bw_testkit::fakes::{MemoryState, MemoryStorage};

fn patch() -> SettingsPatch {
    SettingsPatch::default()
}

#[tokio::test(start_paused = true)]
async fn the_settings_in_effect_read_back_by_their_keys() {
    let setup = Setup {
        settings: Settings::new(folder()),
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    let view = fixture.engine.settings();

    let json = serde_json::to_value(&view).expect("serialize");
    assert_eq!(json["connections.per_job"], 8);
    assert_eq!(json["connections.per_host"], 16);
    assert_eq!(json["connections.global"], 64);
    assert_eq!(json["connections.min_segment"], "1MiB");
    assert_eq!(json["connections.read_timeout"], "30s");
    assert_eq!(json["connections.stall_after"], "10s");
    assert_eq!(json["retry.max_attempts"], 10);
    assert_eq!(json["retry.base"], "1s");
    assert_eq!(json["retry.cap"], "5m");
    assert_eq!(json["retry.max_after"], "1h");
    assert_eq!(json["resume.on_remote_change"], "restart");
    assert_eq!(json["storage.preallocate"], "auto");
    assert_eq!(json["storage.conflict"], "rename");
    assert_eq!(json["update.check"], true);
    assert_eq!(json["update.channel"], "stable");
    assert_eq!(json["storage.default_dir"], folder().display().to_string());
    assert_eq!(json["capture.min_size"], "1MiB");
    assert_eq!(json["capture.site_rules"], serde_json::json!([]));
    assert_eq!(json["capture.dialog"], "when_needed");
}

#[tokio::test(start_paused = true)]
async fn a_patch_changes_only_its_keys_and_outlives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let change = SettingsPatch {
        connections_per_job: Some(4),
        connections_per_host: Some(6),
        connections_global: Some(100),
        min_segment: Some("4MiB".to_owned()),
        read_timeout: Some("2m".to_owned()),
        stall_after: Some("1m".to_owned()),
        preallocate: Some(Preallocate::None),
        on_remote_change: Some(RemoteChange::Trust),
        update_check: Some(false),
        update_channel: Some(UpdateChannel::Beta),
        ..patch()
    };

    let view = fixture.engine.patch_settings(&change).await.expect("patch");

    assert_eq!(view.connections.per_job, 4);
    assert_eq!(view.connections.per_host, 6);
    assert_eq!(view.connections.global, 100);
    assert_eq!(view.connections.min_segment, "4MiB");
    assert_eq!(view.connections.read_timeout, "2m");
    assert_eq!(view.connections.stall_after, "1m");
    assert_eq!(view.storage.preallocate, Preallocate::None);
    assert_eq!(view.resume.on_remote_change, RemoteChange::Trust);
    assert!(!view.update.check);
    assert_eq!(view.update.channel, UpdateChannel::Beta);
    assert_eq!(
        view.retry.max_attempts, 10,
        "keys the patch leaves out keep their value"
    );
    assert_eq!(fixture.engine.settings(), view);
    assert!(fixture.events.events().contains(&DomainEvent::SettingsChanged));
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(restarted.engine.settings(), view);
}

#[tokio::test(start_paused = true)]
async fn the_capture_settings_round_trip_and_keep_their_last_rule() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let change = SettingsPatch {
        capture_min_size: Some("4MiB".to_owned()),
        capture_site_rules: Some(vec![
            site_rule("example.com", SiteRule::Never),
            site_rule("example.com", SiteRule::Always),
            site_rule("other.org", SiteRule::Never),
        ]),
        capture_dialog: Some(CaptureDialog::Always),
        ..patch()
    };

    let view = fixture.engine.patch_settings(&change).await.expect("patch");

    assert_eq!(view.capture.min_size, "4MiB");
    assert_eq!(view.capture.dialog, CaptureDialog::Always);
    assert_eq!(
        view.capture.site_rules,
        vec![
            site_rule("example.com", SiteRule::Always),
            site_rule("other.org", SiteRule::Never),
        ],
        "a site listed twice keeps its last rule, at the place the first held"
    );
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(restarted.engine.settings(), view);
}

fn refused_counts() -> Vec<SettingsPatch> {
    vec![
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
            connections_per_host: Some(0),
            ..patch()
        },
        SettingsPatch {
            connections_per_host: Some(65),
            ..patch()
        },
        SettingsPatch {
            connections_global: Some(0),
            ..patch()
        },
        SettingsPatch {
            connections_global: Some(257),
            ..patch()
        },
    ]
}

fn refused_texts() -> Vec<SettingsPatch> {
    vec![
        SettingsPatch {
            read_timeout: Some("4s".to_owned()),
            ..patch()
        },
        SettingsPatch {
            read_timeout: Some("11m".to_owned()),
            ..patch()
        },
        SettingsPatch {
            stall_after: Some("500ms".to_owned()),
            ..patch()
        },
        SettingsPatch {
            stall_after: Some("30s".to_owned()),
            ..patch()
        },
        SettingsPatch {
            read_timeout: Some("10s".to_owned()),
            ..patch()
        },
        SettingsPatch {
            retry_base: Some("10m".to_owned()),
            ..patch()
        },
        SettingsPatch {
            retry_max_after: Some("0s".to_owned()),
            ..patch()
        },
        SettingsPatch {
            default_dir: Some("relative/folder".to_owned()),
            ..patch()
        },
    ]
}

fn refused_capture_texts() -> Vec<SettingsPatch> {
    vec![
        SettingsPatch {
            capture_min_size: Some("0B".to_owned()),
            ..patch()
        },
        SettingsPatch {
            capture_min_size: Some("11 GiB".to_owned()),
            ..patch()
        },
        SettingsPatch {
            capture_min_size: Some("soon".to_owned()),
            ..patch()
        },
        SettingsPatch {
            capture_site_rules: Some(vec![site_rule("", SiteRule::Never)]),
            ..patch()
        },
        SettingsPatch {
            capture_site_rules: Some(vec![site_rule(&"s".repeat(254), SiteRule::Never)]),
            ..patch()
        },
    ]
}

fn site_rule(site: &str, rule: SiteRule) -> SiteRuleView {
    SiteRuleView {
        site: site.to_owned(),
        rule,
    }
}

#[tokio::test(start_paused = true)]
async fn one_invalid_value_leaves_every_setting_as_it_was() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let before = fixture.engine.settings();
    let refused = refused_counts()
        .into_iter()
        .chain(refused_texts())
        .chain(refused_capture_texts());

    for change in refused {
        let result = fixture.engine.patch_settings(&change).await;
        assert!(
            matches!(
                result,
                Err(AppError::InvalidInput(_)
                    | AppError::Pair { .. }
                    | AppError::Setting(_)
                    | AppError::Folder(_))
            ),
            "{change:?} gave {result:?}"
        );
    }

    assert_eq!(fixture.engine.settings(), before);
    assert_eq!(state.setting("connections.per_job").await.expect("read"), None);
    assert!(!fixture.events.events().contains(&DomainEvent::SettingsChanged));
}

#[tokio::test(start_paused = true)]
async fn a_stored_value_this_build_refuses_falls_back_to_the_default() {
    let state = Arc::new(MemoryState::default());
    let stored = |key: &str, value: &str| StateWrite::PutSetting {
        key: key.to_owned(),
        value: value.to_owned(),
    };
    state
        .commit(vec![
            stored("connections.per_job", "999"),
            stored("connections.per_host", "65"),
            stored("connections.global", "100"),
            stored("retry.max_attempts", "\"many\""),
            stored("retry.cap", "\"10m\""),
            stored("capture.min_size", "\"soon\""),
            stored("capture.dialog", "\"whenever\""),
            stored("capture.site_rules", r#"[{"site":"a","rule":"maybe"}]"#),
        ])
        .await
        .expect("store");

    let fixture = Fixture::start_on(state, GatedProtocol::open()).await;

    let view = fixture.engine.settings();
    assert_eq!(view.connections.per_job, 8);
    assert_eq!(view.connections.per_host, 16);
    assert_eq!(
        view.connections.global, 100,
        "the valid stored value still applies"
    );
    assert_eq!(view.retry.max_attempts, 10);
    assert_eq!(view.retry.cap, "10m", "the valid stored value still applies");
    assert_eq!(view.capture.min_size, "1MiB");
    assert_eq!(view.capture.dialog, CaptureDialog::WhenNeeded);
    assert!(view.capture.site_rules.is_empty());
}

#[tokio::test(start_paused = true)]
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

#[tokio::test(start_paused = true)]
async fn a_new_default_folder_leaves_jobs_already_added_where_they_are() {
    let fixture = Fixture::start(GatedProtocol::gated_at(BLOCK)).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let job = fixture.engine.add(add).await.expect("add");
    fixture.wait_for(job.id, |job| job.content.completed_bytes == BLOCK).await;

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

async fn refused_folder(storage: MemoryStorage, name: &str) -> (Fixture, FolderRefusal) {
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

    let Err(AppError::Folder(refusal)) = result else {
        panic!("{name} gave {result:?}");
    };
    (fixture, refusal)
}

#[tokio::test(start_paused = true)]
async fn a_download_folder_that_does_not_exist_is_refused() {
    let storage = MemoryStorage::default().with_folder(folder());

    let (fixture, refusal) = refused_folder(storage, "missing").await;

    let reason = refusal.reason;
    assert_eq!(refusal.rule, FolderRule::NotFound);
    assert!(reason.contains("storage.default_dir"), "{reason}");
    assert!(reason.contains("existing folder"), "{reason}");
    assert_eq!(
        fixture.engine.settings().storage.default_dir,
        folder().display().to_string()
    );
}

#[tokio::test(start_paused = true)]
async fn a_download_folder_that_cannot_be_written_is_refused() {
    let storage = MemoryStorage::default()
        .with_folder(folder())
        .with_read_only_folder(folder().join("locked"));

    let (fixture, refusal) = refused_folder(storage, "locked").await;

    let reason = refusal.reason;
    assert_eq!(refusal.rule, FolderRule::NotWritable);
    assert!(reason.contains("not writable"), "{reason}");
    assert!(!fixture.events.events().contains(&DomainEvent::SettingsChanged));
}
