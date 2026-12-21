//! The limit settings (ARCHITECTURE §12.4): `limits.download` and
//! `limits.presets`, the engine's limit set through them, and queue limits
//! kept with the queue.

mod support;

use std::sync::Arc;

use bw_app::{AppError, Layers, NewQueue, QueueChange};
use bw_core::api::settings::SettingsPatch;
use bw_core::ports::StatePort;
use bw_testkit::fakes::MemoryState;
use serde_json::{Value, json};
use support::{Fixture, GatedProtocol, Setup};

fn read(fixture: &Fixture, key: &str) -> Value {
    serde_json::to_value(fixture.engine.settings()).expect("serialize")[key].clone()
}

#[tokio::test(start_paused = true)]
async fn the_engine_is_unlimited_and_offers_three_presets_by_default() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    assert_eq!(read(&fixture, "limits.download"), Value::Null);
    assert_eq!(read(&fixture, "limits.presets"), json!(["1MB", "5MB", "10MB"]));
}

#[tokio::test(start_paused = true)]
async fn the_engine_limit_is_stored_as_its_setting_and_outlives_a_restart() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;

    let set = fixture
        .engine
        .set_download_limit(Some(500_000))
        .await
        .expect("set");

    assert_eq!(set, Some(500_000));
    assert_eq!(read(&fixture, "limits.download"), "500KB");
    let stored = state.setting("limits.download").await.expect("read");
    assert_eq!(stored.as_deref(), Some("\"500KB\""));
    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    assert_eq!(read(&restarted, "limits.download"), "500KB");
    assert_eq!(
        restarted.engine.set_download_limit(None).await.expect("set"),
        None
    );
    assert_eq!(read(&restarted, "limits.download"), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn unlimited_or_null_lifts_the_engine_limit() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    fixture
        .engine
        .set_download_limit(Some(5_000_000))
        .await
        .expect("set");

    let lifted = SettingsPatch {
        download_limit: Some(Some("unlimited".to_owned())),
        ..SettingsPatch::default()
    };
    fixture.engine.patch_settings(&lifted).await.expect("patch");

    assert_eq!(read(&fixture, "limits.download"), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn limits_outside_one_kb_to_100_gb_per_second_are_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    for limit in [999, 100_000_000_001] {
        let refused = fixture.engine.set_download_limit(Some(limit)).await;
        assert!(matches!(refused, Err(AppError::InvalidInput(_))), "{limit}");
    }
    for text in ["999B", "0", "5 apples", "1TB"] {
        let patch = SettingsPatch {
            download_limit: Some(Some(text.to_owned())),
            ..SettingsPatch::default()
        };
        let refused = fixture.engine.patch_settings(&patch).await;
        assert!(matches!(refused, Err(AppError::InvalidInput(_))), "{text}");
    }
    assert_eq!(read(&fixture, "limits.download"), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn presets_read_back_slowest_first_each_once_and_number_at_most_eight() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let presets = |list: &[&str]| SettingsPatch {
        limit_presets: Some(list.iter().map(|text| (*text).to_owned()).collect()),
        ..SettingsPatch::default()
    };

    let patch = presets(&["10MB", "500KB", "10000KB", "1MiB"]);
    fixture.engine.patch_settings(&patch).await.expect("patch");
    assert_eq!(read(&fixture, "limits.presets"), json!(["500KB", "1MiB", "10MB"]));

    let nine = presets(&["1MB"; 9]);
    let refused = fixture.engine.patch_settings(&nine).await;
    assert!(matches!(refused, Err(AppError::InvalidInput(_))));
    fixture.engine.patch_settings(&presets(&[])).await.expect("patch");
    assert_eq!(read(&fixture, "limits.presets"), json!([]));
}

#[tokio::test(start_paused = true)]
async fn a_variable_can_set_the_engine_limit_and_then_fixes_it() {
    let layers = Layers {
        environment: vec![("BITWIRE_LIMITS_DOWNLOAD".into(), "2MB".into())],
        ..Layers::default()
    };
    let setup = Setup {
        layers,
        ..Setup::default()
    };
    let fixture = Fixture::start_with(setup, GatedProtocol::open()).await;

    assert_eq!(read(&fixture, "limits.download"), "2MB");
    let refused = fixture.engine.set_download_limit(None).await;
    assert!(matches!(refused, Err(AppError::InvalidInput(_))));
    assert_eq!(read(&fixture, "limits.download"), "2MB");
}

#[tokio::test(start_paused = true)]
async fn a_queue_keeps_its_limit_until_it_is_removed() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    let new = NewQueue {
        name: "Night".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: Some(2_000_000),
    };
    let queue = fixture.engine.create_queue(new).await.expect("create");
    assert_eq!(queue.download_limit, Some(2_000_000));

    let too_slow = QueueChange {
        download_limit: Some(Some(10)),
        ..QueueChange::default()
    };
    let refused = fixture.engine.update_queue(queue.id, too_slow).await;
    assert!(matches!(refused, Err(AppError::InvalidInput(_))));
    let renamed = QueueChange {
        name: Some("Late".to_owned()),
        ..QueueChange::default()
    };
    fixture
        .engine
        .update_queue(queue.id, renamed)
        .await
        .expect("update");

    drop(fixture);
    let restarted = Fixture::start_on(state, GatedProtocol::open()).await;
    let kept = restarted.engine.queue(queue.id).await.expect("queue");
    assert_eq!(kept.download_limit, Some(2_000_000));
    let lifted = QueueChange {
        download_limit: Some(None),
        ..QueueChange::default()
    };
    let lifted = restarted
        .engine
        .update_queue(queue.id, lifted)
        .await
        .expect("update");
    assert_eq!(lifted.download_limit, None);
}
