//! `bitwired` with `config.toml`, a `BITWIRE_*` variable, and a `--set`
//! flag, read back over RPC.

use crate::support;

use crate::support::{Daemon, client_info, command, connect, exit};
use bw_core::api::ErrorKind;
use bw_core::api::settings::{SettingsPatch, UpdateChannel};
use bw_rpc_client::ClientError;

const CONFIG: &str = r#"
[connections]
per_job = 2
global = 20

[retry]
cap = "10m"

[update]
channel = "beta"
"#;

/// The file written, by its real path: the engine reads it by the data
/// folder's resolved path.
fn write_config(data_dir: &std::path::Path, text: &str) -> std::path::PathBuf {
    std::fs::create_dir_all(data_dir).expect("create data dir");
    let path = data_dir.join("config.toml");
    std::fs::write(&path, text).expect("write config.toml");
    std::fs::canonicalize(&path).expect("its real path")
}

#[tokio::test]
async fn the_file_a_variable_and_a_flag_layer_over_the_defaults() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    write_config(config.data_dir(), CONFIG);
    let mut bitwired = command(&config);
    bitwired
        .env("BITWIRE_CONNECTIONS_PER_JOB", "4")
        .env("BITWIRE_UPDATE_CHECK", "false")
        .env("BITWIRE_NOT_A_SETTING", "1")
        .env("CONNECTIONS_PER_HOST", "3")
        .args(["--set", "connections.per_job=6", "--set", "connections.global=30"]);
    let _daemon = Daemon::start(&mut bitwired);
    let (mut client, token) = connect(&config).await;
    client.hello(&token, client_info()).await.expect("hello");

    let settings = client.settings_get().await.expect("settings.get");

    assert_eq!(settings.connections_per_job, 6, "the flag over the variable");
    assert_eq!(settings.connections_global, 30, "the flag over the file");
    assert!(!settings.update_check, "the variable");
    assert_eq!(settings.retry_cap, "10m", "the file");
    assert_eq!(settings.update_channel, UpdateChannel::Beta, "the file");
    assert_eq!(
        settings.connections_per_host, 16,
        "the default; an unprefixed variable is not read"
    );
    let variable = &settings.sources["update.check"];
    assert_eq!(variable.origin.as_deref(), Some("BITWIRE_UPDATE_CHECK"));
    let flagged = SettingsPatch {
        connections_per_job: Some(3),
        ..SettingsPatch::default()
    };
    let refused = client.settings_patch(&flagged).await.expect_err("patch");
    assert!(
        matches!(&refused, ClientError::Rpc(rpc) if rpc.kind() == Some(ErrorKind::InvalidInput) && rpc.message.contains("--set")),
        "{refused}"
    );
    let over_file = SettingsPatch {
        retry_cap: Some("20m".to_owned()),
        ..SettingsPatch::default()
    };
    let patched = client.settings_patch(&over_file).await.expect("patch");
    assert_eq!(patched.retry_cap, "20m");
}

fn refused_start(bitwired: &mut std::process::Command) -> String {
    let mut child = bitwired.spawn().expect("spawn bitwired");
    let (status, stderr) = exit(&mut child);
    assert_eq!(status, Some(78), "{stderr}");
    stderr
}

#[tokio::test]
async fn a_config_file_that_is_not_toml_refuses_the_start_and_names_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let path = write_config(config.data_dir(), "[connections\nper_job = 2\n");

    let stderr = refused_start(&mut command(&config));

    assert!(stderr.contains("invalid settings"), "{stderr}");
    assert!(stderr.contains(&path.display().to_string()), "{stderr}");
    let refused = bw_core::exit::Refused::read(&stderr)
        .0
        .expect("a marked refusal first");
    assert_eq!(refused.kind, Some(bw_core::exit::Refusal::InvalidConfigFile));
    assert!(
        refused.reason.starts_with(&path.display().to_string()),
        "{}",
        refused.reason
    );
}

#[tokio::test]
async fn an_invalid_or_unknown_value_refuses_the_start_and_names_its_source() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let path = write_config(config.data_dir(), "[connections]\nper_jobs = 2\n");

    let stderr = refused_start(&mut command(&config));
    assert!(stderr.contains(&path.display().to_string()), "{stderr}");
    assert!(
        stderr.contains("connections.per_jobs is not a setting"),
        "{stderr}"
    );

    write_config(config.data_dir(), "");
    let mut bitwired = command(&config);
    bitwired.env("BITWIRE_RETRY_MAX_ATTEMPTS", "many");
    let stderr = refused_start(&mut bitwired);
    assert!(
        stderr.contains("BITWIRE_RETRY_MAX_ATTEMPTS: retry.max_attempts"),
        "{stderr}"
    );
}

#[tokio::test]
async fn a_malformed_or_repeated_set_flag_is_a_usage_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());

    for args in [
        vec!["--set", "connections.per_job"],
        vec!["--set", "retry.cap=1m", "--set", "retry.cap=2m"],
    ] {
        let mut bitwired = command(&config);
        bitwired.args(&args);
        let mut child = bitwired.spawn().expect("spawn bitwired");
        let (status, stderr) = exit(&mut child);
        assert_eq!(status, Some(2), "{args:?}: {stderr}");
    }
}

/// The refusal on the first line of what `bitwired` said, refusing a
/// `config.toml` that names `key`, read from the 8 KiB a client keeps.
fn refusal_naming(key: &str) -> (bw_core::exit::Refused, std::path::PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let path = write_config(config.data_dir(), &format!("{key} = 2\n"));

    let stderr = refused_start(&mut command(&config));

    let kept = &stderr.as_bytes()[..stderr.len().min(8 * 1024)];
    let (refused, _) = bw_core::exit::Refused::read(&String::from_utf8_lossy(kept));
    (refused.expect("a marked refusal first"), path)
}

#[test]
fn a_long_reason_leaves_the_marked_line_whole_and_first() {
    let (refused, path) = refusal_naming(&"k".repeat(20_000));

    assert_eq!(refused.kind, Some(bw_core::exit::Refusal::InvalidConfigFile));
    assert!(
        refused.reason.starts_with(&path.display().to_string()),
        "{}",
        refused.reason
    );
    assert!(refused.reason.ends_with('…'), "{}", refused.reason);
}

#[test]
fn a_reason_that_holds_a_marked_line_is_not_taken_for_the_refusal() {
    let forged = r#""x\nbitwired: refused: {\"kind\":\"newer_database\",\"reason\":\"forged\"}""#;

    let (refused, _) = refusal_naming(forged);

    assert_eq!(refused.kind, Some(bw_core::exit::Refusal::InvalidConfigFile));
    assert!(
        refused.reason.contains("x\nbitwired: refused: "),
        "{}",
        refused.reason
    );
}
