//! `bitwired --config-dir`: where `config.toml` is read from.

mod support;

use std::io::Read;
use std::path::Path;

use bw_engine::EngineConfig;
use support::{client_info, command, connect};

fn write_config(folder: &Path, per_job: u16) {
    std::fs::create_dir_all(folder).expect("create folder");
    let text = format!("[connections]\nper_job = {per_job}\n");
    std::fs::write(folder.join("config.toml"), text).expect("write config.toml");
}

/// `connections.per_job` of a started engine, and what it said on stderr.
async fn run(config: &EngineConfig) -> (u16, String) {
    let mut child = command(config).spawn().expect("spawn bitwired");
    let (mut client, token) = connect(config).await;
    client.hello(&token, client_info()).await.expect("hello");
    let settings = client.settings_get().await.expect("settings.get");
    child.kill().expect("kill bitwired");
    child.wait().expect("wait for bitwired");
    let mut said = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut said)
        .expect("read stderr");
    (settings.connections_per_job, said)
}

#[tokio::test]
async fn the_file_in_the_config_folder_is_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = support::config_in(dir.path());
    config.config_dir = dir.path().join("config");
    write_config(&config.config_dir, 3);

    let (per_job, said) = run(&config).await;

    assert_eq!(per_job, 3);
    assert!(!said.contains("notice"), "{said}");
}

#[tokio::test]
async fn a_file_only_in_the_data_folder_is_not_read_and_is_left_where_it_is() {
    let dir = tempfile::tempdir().expect("temp dir");
    let mut config = support::config_in(dir.path());
    config.config_dir = dir.path().join("config");
    write_config(&config.data_dir, 3);

    let (per_job, said) = run(&config).await;

    assert_eq!(per_job, 8, "the default");
    let old = config.data_dir.join("config.toml");
    assert!(old.is_file(), "the file stays");
    assert!(said.contains(&format!("{} is not read", old.display())), "{said}");
    let current = config.config_dir.join("config.toml");
    assert!(said.contains(&current.display().to_string()), "{said}");
}

#[tokio::test]
async fn without_a_config_folder_flag_the_data_folder_holds_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    write_config(&config.data_dir, 3);
    let mut bitwired = std::process::Command::new(env!("CARGO_BIN_EXE_bitwired"));
    bitwired
        .arg("--data-dir")
        .arg(&config.data_dir)
        .stderr(std::process::Stdio::null());
    let mut child = bitwired.spawn().expect("spawn bitwired");
    let (mut client, token) = connect(&config).await;
    client.hello(&token, client_info()).await.expect("hello");

    let settings = client.settings_get().await.expect("settings.get");

    assert_eq!(settings.connections_per_job, 3);
    child.kill().expect("kill bitwired");
    child.wait().expect("wait for bitwired");
}
