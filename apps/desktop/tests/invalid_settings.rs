//! An engine that refuses the settings it was given, and the way out. The
//! stand-in is this test binary run as `engine`: it starts the real engine
//! library and ends as `bitwired` does when that refuses.

use std::path::{Path, PathBuf};
use std::process::Command;

use bitwire_desktop::link::{self, Failure, Reason};
use bitwire_desktop::settings_file;
use bw_core::paths;
use bw_engine::{Engine, EngineConfig};

const DATA_DIR: &str = "BITWIRE_TEST_DATA_DIR";
const BAD_FILE: &str = "[connections]\nper_jobs = 2\n";

#[test]
#[ignore = "run by the tests below as a process of its own"]
fn engine() {
    let Some(data_dir) = std::env::var_os(DATA_DIR) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(async {
        match Engine::start(EngineConfig::for_data_dir(data_dir.into())).await {
            Ok(engine) => {
                engine.stop_requested().await;
                engine.shutdown().await;
            }
            Err(error) => {
                eprintln!("bitwired: {error}");
                std::process::exit(i32::from(error.exit_code()));
            }
        }
    });
}

/// A launcher the shell runs as `<launcher> --data-dir <dir>`.
fn launcher(dir: &Path, environment: &str) -> PathBuf {
    let script = dir.join("engine.sh");
    let text = format!(
        "#!/bin/sh\n{environment}\nBITWIRE_TEST_DATA_DIR=\"$2\" exec '{}' --exact engine --ignored --test-threads=1 --nocapture\n",
        std::env::current_exe().expect("this test binary").display()
    );
    let status = Command::new("sh")
        .args(["-c", "printf '%s' \"$1\" > \"$0\" && chmod 755 \"$0\""])
        .arg(&script)
        .arg(text)
        .status()
        .expect("spawn sh");
    assert!(status.success(), "{status}");
    script
}

async fn refused(data_dir: &Path, engine: &Path) -> Failure {
    link::open(data_dir, engine)
        .await
        .map(|(_, info)| info)
        .expect_err("the engine refuses")
}

fn write_config(data_dir: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(data_dir).expect("data dir");
    let path = paths::config_file(data_dir);
    std::fs::write(&path, text).expect("write config.toml");
    path
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_config_file_is_an_invalid_configuration_with_the_engines_message() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = write_config(&data_dir, BAD_FILE);

    let failure = refused(&data_dir, &launcher(dir.path(), "")).await;

    assert_eq!(failure.reason, Reason::InvalidConfiguration);
    assert!(failure.cause.contains(&path.display().to_string()), "{failure}");
    assert!(
        failure.cause.contains("connections.per_jobs is not a setting"),
        "{failure}"
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_variable_is_named_and_is_not_a_file_to_set_aside() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    write_config(&data_dir, "");
    let engine = launcher(dir.path(), "export BITWIRE_RETRY_MAX_ATTEMPTS=many");

    let failure = refused(&data_dir, &engine).await;

    assert_eq!(failure.reason, Reason::InvalidSettings);
    assert!(failure.cause.contains("BITWIRE_RETRY_MAX_ATTEMPTS"), "{failure}");
}

#[cfg(unix)]
#[tokio::test]
async fn another_exit_is_not_an_invalid_configuration() {
    let dir = tempfile::tempdir().expect("temp dir");

    let failure = refused(&dir.path().join("data"), Path::new("false")).await;

    assert_eq!(failure.reason, Reason::Other);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn setting_the_file_aside_starts_the_engine_and_keeps_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = write_config(&data_dir, BAD_FILE);
    let engine = launcher(dir.path(), "");
    refused(&data_dir, &engine).await;

    let aside = settings_file::set_aside(&data_dir, "2026-12-21").expect("set aside");
    let (_client, _info) = link::open(&data_dir, &engine).await.expect("starts on defaults");

    let saved = data_dir.join("config.toml.broken-2026-12-21");
    assert_eq!(aside.saved_name(), "config.toml.broken-2026-12-21");
    assert!(!path.exists());
    assert_eq!(std::fs::read_to_string(saved).expect("saved file"), BAD_FILE);
    link::stop(&data_dir).await.expect("stop");
}

#[test]
fn a_file_set_aside_before_is_never_replaced() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("config.toml.broken-2026-12-21"), "first").expect("write");
    write_config(dir.path(), "second");

    let aside = settings_file::set_aside(dir.path(), "2026-12-21").expect("set aside");

    assert_eq!(aside.saved_name(), "config.toml.broken-2026-12-21-2");
    let first = std::fs::read_to_string(dir.path().join("config.toml.broken-2026-12-21"));
    assert_eq!(first.expect("first file"), "first");
}

#[test]
fn a_file_put_back_has_its_name_and_its_text() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = write_config(dir.path(), BAD_FILE);

    settings_file::set_aside(dir.path(), "2026-12-21")
        .expect("set aside")
        .put_back()
        .expect("put back");

    assert_eq!(std::fs::read_to_string(path).expect("config.toml"), BAD_FILE);
}

#[test]
fn without_a_file_there_is_nothing_to_set_aside() {
    let dir = tempfile::tempdir().expect("temp dir");

    let error = settings_file::set_aside(dir.path(), "2026-12-21").expect_err("no file");

    assert!(error.contains("config.toml"), "{error}");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_valid_config_file_is_still_read_by_a_normal_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    write_config(&data_dir, "[connections]\nper_job = 3\n");
    let engine = launcher(dir.path(), "");

    let (mut client, _info) = link::open(&data_dir, &engine).await.expect("starts");

    assert_eq!(
        client.settings_get().await.expect("settings").connections_per_job,
        3
    );
    link::stop(&data_dir).await.expect("stop");
}
