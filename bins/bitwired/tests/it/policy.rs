//! The managed policy at boot, with the engine started in this process (ARCHITECTURE §12.4): read from its location,
//! above every other layer, and a policy that cannot be read refuses the
//! start.

use std::path::Path;
use std::sync::Arc;

use bw_core::api::ClientInfo;
use bw_core::api::settings::{SettingLayer, SettingsView};
use bw_core::exit;
use bw_engine::{Engine, EngineConfig, NoPolicy, StartError, TomlPolicy};
use bw_rpc_client::{Client, read_token};

fn config(folder: &Path) -> EngineConfig {
    let policy = Arc::new(TomlPolicy::new(folder.join("policy.toml")));
    let mut config =
        EngineConfig::for_folders(folder.join("data"), folder.join("config")).with_policy(policy);
    config.download_dir = folder.join("downloads");
    config
}

async fn settings_of(config: &EngineConfig) -> SettingsView {
    let engine = Engine::start(config.clone()).await.expect("engine starts");
    let token = read_token(config.data_dir()).expect("token");
    let mut client = Client::connect(config.endpoint()).await.expect("connect");
    let info = ClientInfo {
        name: "policy-test".into(),
        version: "0".into(),
    };
    client.hello(&token, info).await.expect("hello");
    let settings = client.settings_get().await.expect("settings.get");
    engine.shutdown().await;
    settings
}

async fn refusal(config: EngineConfig) -> StartError {
    match Engine::start(config).await {
        Err(error) => error,
        Ok(engine) => {
            engine.shutdown().await;
            panic!("started");
        }
    }
}

#[tokio::test]
async fn the_policy_file_locks_its_keys_over_the_config_file_and_flags() {
    let folder = tempfile::tempdir().expect("temp dir");
    let mut config = config(folder.path());
    std::fs::create_dir_all(config.config_dir()).expect("config folder");
    std::fs::write(
        config.config_dir().join("config.toml"),
        "[connections]\nper_job = 4\n",
    )
    .expect("config.toml");
    std::fs::write(folder.path().join("policy.toml"), "[connections]\nper_job = 6\n").expect("policy");
    config.settings_flags = vec![("connections.per_job".into(), "5".into())];

    let settings = settings_of(&config).await;

    assert_eq!(settings.connections_per_job, 6);
    let source = &settings.sources["connections.per_job"];
    assert_eq!(source.layer, SettingLayer::Policy);
    let file = folder.path().join("policy.toml").display().to_string();
    assert_eq!(source.origin.as_deref(), Some(file.as_str()));
}

#[tokio::test]
async fn no_policy_file_is_no_policy() {
    let folder = tempfile::tempdir().expect("temp dir");

    let settings = settings_of(&config(folder.path())).await;

    assert_eq!(settings.connections_per_job, 8);
    assert_eq!(
        settings.sources["connections.per_job"].layer,
        SettingLayer::Default
    );
}

#[tokio::test]
async fn an_unmanaged_engine_reads_no_policy_though_a_file_is_there() {
    let folder = tempfile::tempdir().expect("temp dir");
    std::fs::write(folder.path().join("policy.toml"), "[connections]\nper_job = 6\n").expect("policy");
    let mut config = config(folder.path());
    config.policy = Arc::new(NoPolicy);

    let settings = settings_of(&config).await;

    assert_eq!(settings.connections_per_job, 8);
}

#[tokio::test]
async fn a_policy_that_is_not_toml_refuses_the_start_and_names_the_file() {
    let folder = tempfile::tempdir().expect("temp dir");
    std::fs::write(folder.path().join("policy.toml"), "connections = = 6").expect("policy");

    let error = refusal(config(folder.path())).await;

    let StartError::Policy(reason) = &error else {
        panic!("refused for another reason: {error}");
    };
    assert!(reason.contains("policy.toml"), "{reason}");
    assert_eq!(error.exit_code(), exit::INVALID_POLICY);
}

#[tokio::test]
async fn a_policy_naming_no_setting_starts_and_says_which_it_left_out() {
    let folder = tempfile::tempdir().expect("temp dir");
    std::fs::write(
        folder.path().join("policy.toml"),
        "[connections]\nper_job = 6\n\n[remote]\nenabled = false\n",
    )
    .expect("policy");
    let config = config(folder.path());

    let engine = Engine::start(config).await.expect("starts");
    let notices = engine.policy_notices();
    engine.shutdown().await;

    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("remote.enabled"), "{notices:?}");
    assert!(notices[0].contains("policy.toml"), "{notices:?}");
}

#[tokio::test]
async fn a_policy_value_a_setting_refuses_refuses_the_start_naming_the_key() {
    let folder = tempfile::tempdir().expect("temp dir");
    std::fs::write(folder.path().join("policy.toml"), "[connections]\nper_job = 99\n").expect("policy");

    let error = refusal(config(folder.path())).await;

    let StartError::Policy(reason) = &error else {
        panic!("refused for another reason: {error}");
    };
    assert!(reason.contains("connections.per_job"), "{reason}");
    assert!(reason.contains("policy.toml"), "{reason}");
}

#[tokio::test]
async fn a_config_value_that_disagrees_with_the_policy_starts_and_is_warned_of_with_its_layer() {
    let folder = tempfile::tempdir().expect("temp dir");
    let config = config(folder.path());
    std::fs::create_dir_all(config.config_dir()).expect("config folder");
    std::fs::write(
        config.config_dir().join("config.toml"),
        "[retry]\nbase = \"2m\"\n",
    )
    .expect("config.toml");
    std::fs::write(folder.path().join("policy.toml"), "[retry]\ncap = \"1m\"\n").expect("policy");

    let engine = Engine::start(config).await.expect("starts");
    let notices = engine.policy_notices();
    engine.shutdown().await;

    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("retry.base"), "{notices:?}");
    assert!(notices[0].contains("config.toml"), "{notices:?}");
}
