//! Keys checked together: a stored pair that holds as a whole outlives a
//! restart, one that does not is left out with a start warning, and a
//! change that breaks a pair is refused (ARCHITECTURE §12.4).

use std::sync::Arc;

use crate::support::{Fixture, GatedProtocol, Setup, folder};
use bw_app::{AppError, ConfigFile, Layers};
use bw_core::api::settings::{
    CategorySetting, IgnoredReason, SettingLayer, SettingsPatch, SettingsView, StartWarning,
};
use bw_core::category::builtin_defaults;
use bw_core::ports::{ManagedPolicy, StatePort, StateWrite};
use bw_core::proxy::ProxyMode;
use bw_testkit::fakes::MemoryState;
use serde_json::{Map, Value, json};

const READ: &str = "connections.read_timeout";
const STALL: &str = "connections.stall_after";

fn timeouts(read: &str, stall: &str) -> SettingsPatch {
    SettingsPatch {
        read_timeout: Some(read.to_owned()),
        stall_after: Some(stall.to_owned()),
        ..SettingsPatch::default()
    }
}

/// The settings once `patch` is stored and the engine starts again on
/// the same store.
async fn restarted_after(patch: SettingsPatch) -> SettingsView {
    let state = Arc::new(MemoryState::default());
    let first = Fixture::start_on(Arc::clone(&state), GatedProtocol::open()).await;
    first.engine.patch_settings(&patch).await.expect("a valid pair");
    let again = Fixture::start_on(state, GatedProtocol::open()).await;
    again.engine.settings()
}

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

async fn started(state: Arc<MemoryState>, layers: Layers) -> SettingsView {
    let setup = Setup {
        state,
        layers,
        ..Setup::default()
    };
    Fixture::start_with(setup, GatedProtocol::open())
        .await
        .engine
        .settings()
}

fn refused(keys: &[&str]) -> StartWarning {
    StartWarning::SettingsPairRefused {
        keys: keys.iter().map(|key| (*key).to_owned()).collect(),
        other: None,
    }
}

/// The keys each start warning names, and the other member the first names.
fn keys_of(view: &SettingsView) -> Vec<Vec<&str>> {
    fn keys(warning: &StartWarning) -> Vec<&str> {
        match warning {
            StartWarning::SettingsPairRefused { keys, .. } => keys.iter().map(String::as_str).collect(),
            StartWarning::BuiltinCategorySetAside { .. } => Vec::new(),
        }
    }
    view.start_warnings.iter().map(keys).collect()
}

fn other_layer(view: &SettingsView) -> Option<(&str, &str, SettingLayer)> {
    match view.start_warnings.first()? {
        StartWarning::SettingsPairRefused {
            other: Some(other), ..
        } => Some((other.key.as_str(), other.value.as_str(), other.source.layer)),
        _ => None,
    }
}

fn read_of_15_seconds_in_the_file() -> Layers {
    Layers {
        file: Some(ConfigFile {
            path: folder().join("config.toml"),
            values: object(json!({ READ: "15s" })),
            ..ConfigFile::default()
        }),
        ..Layers::default()
    }
}

fn read_of_15_seconds_in_the_policy() -> Layers {
    Layers {
        policy: Some(ManagedPolicy {
            origin: "/etc/bitwire/policy.toml".to_owned(),
            values: object(json!({ READ: "15s" })),
            ..ManagedPolicy::default()
        }),
        ..Layers::default()
    }
}

#[tokio::test(start_paused = true)]
async fn a_stored_stall_timeout_past_the_default_read_timeout_outlives_a_restart() {
    let view = restarted_after(timeouts("2m", "1m")).await;

    assert_eq!(view.connections.read_timeout, "2m");
    assert_eq!(view.connections.stall_after, "1m");
    assert_eq!(view.start_warnings, []);
}

#[tokio::test(start_paused = true)]
async fn a_stored_read_timeout_under_the_default_stall_timeout_outlives_a_restart() {
    let view = restarted_after(timeouts("8s", "5s")).await;

    assert_eq!(view.connections.read_timeout, "8s");
    assert_eq!(view.connections.stall_after, "5s");
    assert_eq!(view.start_warnings, []);
}

#[tokio::test(start_paused = true)]
async fn a_stored_retry_base_past_the_default_cap_outlives_a_restart() {
    let view = restarted_after(SettingsPatch {
        retry_base: Some("10m".to_owned()),
        retry_cap: Some("20m".to_owned()),
        ..SettingsPatch::default()
    })
    .await;

    assert_eq!(view.retry.base, "10m");
    assert_eq!(view.retry.cap, "20m");
    assert_eq!(view.start_warnings, []);
}

#[tokio::test(start_paused = true)]
async fn a_stored_manual_proxy_with_its_host_and_port_outlives_a_restart() {
    let view = restarted_after(SettingsPatch {
        proxy_mode: Some(ProxyMode::Manual),
        proxy_host: Some(Some("proxy.example".to_owned())),
        proxy_port: Some(Some(3128)),
        ..SettingsPatch::default()
    })
    .await;

    assert_eq!(view.proxy.mode, ProxyMode::Manual);
    assert_eq!(view.proxy.host.as_deref(), Some("proxy.example"));
    assert_eq!(view.proxy.port, Some(3128));
}

#[tokio::test(start_paused = true)]
async fn a_stored_category_named_as_a_renamed_built_in_one_was_outlives_a_restart() {
    let builtin = builtin_defaults()
        .iter()
        .map(|category| {
            let mut setting = CategorySetting::from(category);
            if category.id == "documents" {
                "Papers".clone_into(&mut setting.name);
            }
            setting
        })
        .collect();
    let notes = CategorySetting {
        id: "notes".to_owned(),
        name: "Documents".to_owned(),
        extensions: vec!["txt".to_owned()],
        folder: None,
    };

    let view = restarted_after(SettingsPatch {
        categories_builtin: Some(builtin),
        categories_user: Some(vec![notes.clone()]),
        ..SettingsPatch::default()
    })
    .await;

    assert_eq!(view.categories.user, vec![notes]);
    let documents = view
        .categories
        .builtin
        .iter()
        .find(|category| category.id == "documents");
    assert_eq!(documents.map(|category| category.name.as_str()), Some("Papers"));
}

#[tokio::test(start_paused = true)]
async fn stored_pairs_that_disagree_take_their_defaults_with_one_warning_each() {
    let state = store_of(json!({
        READ: "15s",
        STALL: "20s",
        "retry.base": "4m",
        "retry.cap": "2m",
    }))
    .await;

    let view = started(state, Layers::default()).await;

    assert_eq!(view.connections.read_timeout, "30s");
    assert_eq!(view.connections.stall_after, "10s");
    assert_eq!(view.retry.base, "1ms");
    assert_eq!(view.retry.cap, "5m");
    for key in [READ, STALL, "retry.base", "retry.cap"] {
        assert_eq!(view.sources[key].layer, SettingLayer::Default, "{key}");
    }
    let warnings = [refused(&["retry.base", "retry.cap"]), refused(&[STALL, READ])];
    assert_eq!(view.start_warnings, warnings);
}

#[tokio::test(start_paused = true)]
async fn a_stored_value_that_disagrees_with_the_files_is_left_out_with_a_warning() {
    let state = store_of(json!({ STALL: "20s" })).await;

    let view = started(state, read_of_15_seconds_in_the_file()).await;

    assert_eq!(view.connections.read_timeout, "15s");
    assert_eq!(view.sources[READ].layer, SettingLayer::File);
    assert_eq!(view.connections.stall_after, "10s");
    assert_eq!(keys_of(&view), [vec![STALL]]);
    assert_eq!(other_layer(&view), Some((READ, "15s", SettingLayer::File)));
}

#[tokio::test(start_paused = true)]
async fn a_stored_value_that_disagrees_with_the_policys_is_left_out_with_a_warning() {
    let state = store_of(json!({ STALL: "20s" })).await;

    let view = started(state, read_of_15_seconds_in_the_policy()).await;

    assert_eq!(view.connections.read_timeout, "15s");
    assert_eq!(view.connections.stall_after, "10s");
    assert_eq!(keys_of(&view), [vec![STALL]]);
    assert_eq!(other_layer(&view), Some((READ, "15s", SettingLayer::Policy)));
    let ignored = view.policy.expect("a policy").ignored_keys;
    assert_eq!(ignored.len(), 1, "{ignored:?}");
    assert_eq!(
        (ignored[0].key.as_str(), ignored[0].layer, ignored[0].reason),
        (STALL, SettingLayer::Stored, IgnoredReason::ConflictsWithPolicy)
    );
}

fn names_both_timeouts(result: Result<SettingsView, AppError>) {
    let Err(AppError::Pair { reason, .. }) = result else {
        panic!("not refused as invalid input: {result:?}");
    };
    for key in [READ, STALL] {
        assert!(reason.contains(key), "{key}: {reason}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_patch_that_leaves_a_pair_disagreeing_is_refused_and_stores_nothing() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let before = fixture.engine.settings();

    names_both_timeouts(fixture.engine.patch_settings(&timeouts("15s", "20s")).await);

    assert_eq!(fixture.engine.settings(), before);
    for key in [READ, STALL] {
        assert_eq!(fixture.state.setting(key).await.expect("read"), None, "{key}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_patch_of_one_key_that_agrees_with_the_others_stored_value_is_taken() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let read = SettingsPatch {
        read_timeout: Some("1m".to_owned()),
        ..SettingsPatch::default()
    };
    fixture
        .engine
        .patch_settings(&read)
        .await
        .expect("the read timeout");
    let stall = SettingsPatch {
        stall_after: Some("45s".to_owned()),
        ..SettingsPatch::default()
    };

    let view = fixture
        .engine
        .patch_settings(&stall)
        .await
        .expect("the stall timeout");

    assert_eq!(view.connections.stall_after, "45s");
}

#[tokio::test(start_paused = true)]
async fn a_reset_of_one_key_that_leaves_a_pair_disagreeing_is_refused() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let patch = timeouts("1m", "45s");
    fixture.engine.patch_settings(&patch).await.expect("a valid pair");

    names_both_timeouts(fixture.engine.reset_settings(Some(vec![READ.to_owned()])).await);

    let stored = fixture.state.setting(READ).await.expect("read");
    assert_eq!(stored.as_deref(), Some("\"1m\""));
    assert_eq!(fixture.engine.settings().connections.read_timeout, "1m");
}
