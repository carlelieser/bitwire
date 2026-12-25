//! A write of one key of a pair is checked against the pair as it will be
//! stored: the other key is its stored value, held back at start or not,
//! else its default (ARCHITECTURE §12.4, #558).

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{AppError, ConfigFile, Layers};
use bw_core::api::settings::{
    CategorySetting, PairRefusal, SettingLayer, SettingsPatch, SettingsView, StartWarning,
};
use bw_core::ports::{StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;
use serde_json::{Map, Value, json};

const BASE: &str = "retry.base";
const CAP: &str = "retry.cap";
const READ: &str = "connections.read_timeout";
const STALL: &str = "connections.stall_after";

fn object(values: Value) -> Map<String, Value> {
    let Value::Object(values) = values else {
        panic!("an object");
    };
    values
}

/// A store that holds `values`, each key's value as its JSON text.
async fn store_of(values: Value) -> Arc<MemoryState> {
    let state = Arc::new(MemoryState::default());
    let writes = object(values)
        .into_iter()
        .map(|(key, value)| StateWrite::PutSetting {
            key,
            value: value.to_string(),
        })
        .collect();
    state.commit(writes).await.expect("store");
    state
}

async fn started_on(state: Arc<MemoryState>, layers: Layers) -> Fixture {
    let setup = Setup {
        state,
        layers,
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open()).await
}

/// An engine that started on a store whose base is past its cap.
async fn started_refusing_retry() -> Fixture {
    started_on(
        store_of(json!({ BASE: "20m", CAP: "10m" })).await,
        Layers::default(),
    )
    .await
}

fn retry_base(text: &str) -> SettingsPatch {
    SettingsPatch {
        retry_base: Some(text.to_owned()),
        ..SettingsPatch::default()
    }
}

fn refused(keys: &[&str]) -> StartWarning {
    StartWarning::SettingsPairRefused {
        keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        other: None,
    }
}

fn pair_of(result: Result<SettingsView, AppError>) -> (String, PairRefusal) {
    match result {
        Err(AppError::Pair { reason, refusal }) => (reason, *refusal),
        other => panic!("not refused as a pair: {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_base_past_the_cap_that_is_stored_but_left_out_is_refused_naming_it() {
    let fixture = started_refusing_retry().await;

    let (reason, refusal) = pair_of(fixture.engine.patch_settings(&retry_base("25m")).await);

    assert_eq!(
        reason,
        "retry.base must not exceed retry.cap (10m from your settings)"
    );
    assert_eq!(refusal.keys, [BASE, CAP]);
    assert_eq!(
        (refusal.other.key.as_str(), refusal.other.value.as_str()),
        (CAP, "10m")
    );
    assert_eq!(refusal.other.source.layer, SettingLayer::Stored);
    assert_eq!(
        fixture.state.setting(BASE).await.expect("read").as_deref(),
        Some("\"20m\"")
    );
}

#[tokio::test(start_paused = true)]
async fn a_base_under_the_stored_cap_is_taken_and_brings_the_pair_into_force() {
    let fixture = started_refusing_retry().await;
    assert_eq!(fixture.engine.settings().start_warnings, [refused(&[BASE, CAP])]);

    let view = fixture
        .engine
        .patch_settings(&retry_base("7m"))
        .await
        .expect("a valid pair");

    assert_eq!((view.retry.base.as_str(), view.retry.cap.as_str()), ("7m", "10m"));
    assert_eq!(view.sources[CAP].layer, SettingLayer::Stored);
    assert_eq!(view.start_warnings, []);
    assert_eq!(fixture.engine.settings(), view);
}

#[tokio::test(start_paused = true)]
async fn a_base_past_the_default_cap_is_refused_naming_it_when_no_cap_is_stored() {
    let fixture = Fixture::start(GatedProtocol::open()).await;

    let (reason, refusal) = pair_of(fixture.engine.patch_settings(&retry_base("25m")).await);

    assert_eq!(
        reason,
        "retry.base must not exceed retry.cap (5m from the default)"
    );
    assert_eq!(refusal.other.source.layer, SettingLayer::Default);
    assert_eq!(refusal.other.value, "5m");
}

#[tokio::test(start_paused = true)]
async fn both_keys_of_a_left_out_pair_in_one_patch_are_checked_as_that_pair() {
    let fixture = started_refusing_retry().await;
    let patch = |base: &str, cap: &str| SettingsPatch {
        retry_cap: Some(cap.to_owned()),
        ..retry_base(base)
    };

    let backwards = fixture.engine.patch_settings(&patch("50m", "40m")).await;
    assert!(matches!(backwards, Err(AppError::Pair { .. })), "{backwards:?}");
    assert_eq!(fixture.engine.settings().start_warnings, [refused(&[BASE, CAP])]);

    let view = fixture
        .engine
        .patch_settings(&patch("30m", "40m"))
        .await
        .expect("a valid pair");
    assert_eq!(
        (view.retry.base.as_str(), view.retry.cap.as_str()),
        ("30m", "40m")
    );
    assert_eq!(view.start_warnings, []);
}

#[tokio::test(start_paused = true)]
async fn a_patch_beside_a_left_out_pair_leaves_it_out_with_its_warning() {
    let fixture = started_refusing_retry().await;
    let patch = SettingsPatch {
        max_attempts: Some(3),
        ..SettingsPatch::default()
    };

    let view = fixture
        .engine
        .patch_settings(&patch)
        .await
        .expect("beside the pair");

    assert_eq!(view.retry.max_attempts, 3);
    assert_eq!((view.retry.base.as_str(), view.retry.cap.as_str()), ("1ms", "5m"));
    assert_eq!(view.start_warnings, [refused(&[BASE, CAP])]);
}

#[tokio::test(start_paused = true)]
async fn a_reset_of_the_base_makes_the_left_out_pair_valid_and_brings_it_into_force() {
    let fixture = started_refusing_retry().await;

    let view = fixture
        .engine
        .reset_settings(Some(vec![BASE.to_owned()]))
        .await
        .expect("a valid pair");

    assert_eq!(
        (view.retry.base.as_str(), view.retry.cap.as_str()),
        ("1ms", "10m")
    );
    assert_eq!(view.start_warnings, []);
}

#[tokio::test(start_paused = true)]
async fn a_stored_value_left_out_beside_the_files_names_only_that_key() {
    let layers = Layers {
        file: Some(ConfigFile {
            path: folder().join("config.toml"),
            values: object(json!({ CAP: "5m" })),
            ..ConfigFile::default()
        }),
        ..Layers::default()
    };

    let fixture = started_on(store_of(json!({ BASE: "10m" })).await, layers).await;

    let view = fixture.engine.settings();
    assert_eq!((view.retry.base.as_str(), view.retry.cap.as_str()), ("1ms", "5m"));
    assert_eq!(view.sources[CAP].layer, SettingLayer::File);
    assert_eq!(keys_of(&view), [vec![BASE]]);
    assert_eq!(beside(&view), Some((CAP, "5m", SettingLayer::File)));
}

#[tokio::test(start_paused = true)]
async fn a_stored_key_left_out_beside_a_default_names_that_default() {
    let fixture = started_on(store_of(json!({ STALL: "40s" })).await, Layers::default()).await;

    let view = fixture.engine.settings();

    assert_eq!(keys_of(&view), [vec![STALL]]);
    assert_eq!(beside(&view), Some((READ, "30s", SettingLayer::Default)));
}

fn keys_of(view: &SettingsView) -> Vec<Vec<&str>> {
    fn keys(warning: &StartWarning) -> Vec<&str> {
        match warning {
            StartWarning::SettingsPairRefused { keys, .. } => keys.iter().map(String::as_str).collect(),
            StartWarning::BuiltinCategorySetAside { .. } => Vec::new(),
        }
    }
    view.start_warnings.iter().map(keys).collect()
}

/// The other member of the first pair warning: its key, value and layer.
fn beside(view: &SettingsView) -> Option<(&str, &str, SettingLayer)> {
    match view.start_warnings.first()? {
        StartWarning::SettingsPairRefused {
            other: Some(other), ..
        } => Some((other.key.as_str(), other.value.as_str(), other.source.layer)),
        _ => None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_stall_past_the_stored_read_timeout_that_was_left_out_is_refused_naming_it() {
    let state = store_of(json!({ STALL: "20s", READ: "15s" })).await;
    let fixture = started_on(state, Layers::default()).await;
    let patch = SettingsPatch {
        stall_after: Some("40s".to_owned()),
        ..SettingsPatch::default()
    };

    let (reason, refusal) = pair_of(fixture.engine.patch_settings(&patch).await);

    let expected =
        "connections.stall_after must be shorter than connections.read_timeout (15s from your settings)";
    assert_eq!(reason, expected);
    assert_eq!(refusal.other.key, READ);
}

fn named(id: &str, name: &str) -> CategorySetting {
    CategorySetting {
        id: id.to_owned(),
        name: name.to_owned(),
        extensions: Vec::new(),
        folder: None,
    }
}

fn user_categories(names: &[(&str, &str)]) -> SettingsPatch {
    SettingsPatch {
        categories_user: Some(names.iter().map(|(id, name)| named(id, name)).collect()),
        ..SettingsPatch::default()
    }
}

fn builtin_ids(view: &SettingsView) -> Vec<&str> {
    view.categories
        .builtin
        .iter()
        .map(|category| category.id.as_str())
        .collect()
}

async fn started_with_clashing_video() -> Fixture {
    let user = json!([
        { "id": "mine", "name": "Video", "extensions": [] },
        { "id": "work", "name": "Work", "extensions": [] },
    ]);
    started_on(
        store_of(json!({ "categories.user": user })).await,
        Layers::default(),
    )
    .await
}

#[tokio::test(start_paused = true)]
async fn a_built_in_category_named_as_one_of_the_persons_is_set_aside_and_theirs_all_stay() {
    let fixture = started_with_clashing_video().await;

    let view = fixture.engine.settings();

    let user: Vec<&str> = view
        .categories
        .user
        .iter()
        .map(|category| category.name.as_str())
        .collect();
    assert_eq!(user, ["Video", "Work"]);
    assert!(!builtin_ids(&view).contains(&"video"), "{:?}", builtin_ids(&view));
    assert!(builtin_ids(&view).contains(&"audio"));
    let warning = StartWarning::BuiltinCategorySetAside {
        names: vec!["Video".to_owned()],
    };
    assert_eq!(view.start_warnings, [warning]);
    assert!(
        fixture
            .state
            .setting("categories.user")
            .await
            .expect("read")
            .is_some()
    );
}

#[tokio::test(start_paused = true)]
async fn a_write_that_keeps_the_clash_is_refused_as_a_category_and_a_rename_brings_the_built_in_back() {
    let fixture = started_with_clashing_video().await;

    let kept = user_categories(&[("mine", "video"), ("work", "Work")]);
    let refusal = fixture.engine.patch_settings(&kept).await;
    assert!(matches!(refusal, Err(AppError::Category(_))), "{refusal:?}");

    let renamed = user_categories(&[("mine", "Videos"), ("work", "Work")]);
    let view = fixture.engine.patch_settings(&renamed).await.expect("no clash");
    assert!(builtin_ids(&view).contains(&"video"));
    assert_eq!(view.start_warnings, []);
}

#[tokio::test(start_paused = true)]
async fn a_patch_beside_a_set_aside_category_keeps_it_set_aside() {
    let fixture = started_with_clashing_video().await;
    let patch = SettingsPatch {
        max_attempts: Some(3),
        ..SettingsPatch::default()
    };

    let view = fixture
        .engine
        .patch_settings(&patch)
        .await
        .expect("beside the categories");

    assert!(!builtin_ids(&view).contains(&"video"));
    assert_eq!(view.start_warnings.len(), 1);
}
