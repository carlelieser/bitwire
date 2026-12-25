#![cfg(unix)]
//! An engine that refuses the settings it was given, and the way out. The
//! stand-in is this test binary run as `engine`: it starts the real engine
//! library and ends as `bitwired` does when that refuses.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bitwire_desktop::link::{self, Failure, Folders, Reason};
use bitwire_desktop::settings_file;
use bw_core::{exit, paths};
use bw_engine::{Engine, EngineConfig, NoPolicy, TomlPolicy};

const DATA_DIR: &str = "BITWIRE_TEST_DATA_DIR";
const CONFIG_DIR: &str = "BITWIRE_TEST_CONFIG_DIR";
const POLICY: &str = "BITWIRE_TEST_POLICY";
/// A notice the stand-in says after its refusal, as `bitwired` does.
const NOTICE: &str = "BITWIRE_TEST_NOTICE";
const BAD_FILE: &str = "[connections]\nper_jobs = 2\n";

#[test]
#[ignore = "run by the tests below as a process of its own"]
fn engine() {
    let Some(data_dir) = std::env::var_os(DATA_DIR) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(async {
        let config = match std::env::var_os(CONFIG_DIR) {
            Some(config_dir) => EngineConfig::for_folders(data_dir.into(), config_dir.into()),
            None => EngineConfig::for_data_dir(data_dir.into()),
        };
        let mut config = config.with_policy(Arc::new(NoPolicy));
        if let Some(policy) = std::env::var_os(POLICY) {
            config = config.with_policy(Arc::new(TomlPolicy::new(policy.into())));
        }
        match Engine::start(config).await {
            Ok(engine) => {
                engine.stop_requested().await;
                engine.shutdown().await;
            }
            Err(error) => {
                eprintln!("{}", error.refused().line());
                eprintln!("bitwired: {error}");
                if let Some(notice) = std::env::var_os(NOTICE) {
                    eprintln!("{}", notice.display());
                }
                std::process::exit(i32::from(error.exit_code()));
            }
        }
    });
}

/// A launcher the shell runs as `<launcher> --data-dir <dir> --config-dir <dir>`.
fn launcher(dir: &Path, environment: &str) -> PathBuf {
    let script = dir.join("engine.sh");
    let text = format!(
        "#!/bin/sh\n{environment}\nBITWIRE_TEST_DATA_DIR=\"$2\" BITWIRE_TEST_CONFIG_DIR=\"$4\" exec '{}' --exact {} --ignored --test-threads=1 --nocapture\n",
        std::env::current_exe().expect("this test binary").display(),
        bw_testkit::executable::test_name(module_path!(), "engine"),
    );
    bw_testkit::executable::write_executable(&script, &text);
    script
}

async fn refused(folders: &Folders, engine: &Path) -> Failure {
    link::open(folders, engine)
        .await
        .map(|(_, info)| info)
        .expect_err("the engine refuses")
}

fn write_config(config_dir: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(config_dir).expect("config dir");
    let path = paths::config_file(config_dir);
    std::fs::write(&path, text).expect("write config.toml");
    path
}

/// `path` by its real path, as the engine names the settings file in the
/// data folder: it reads it by the data folder's resolved path.
fn real(path: PathBuf) -> PathBuf {
    std::fs::canonicalize(path).expect("its real path")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_config_file_is_an_invalid_configuration_with_the_engines_message() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = write_config(&data_dir, BAD_FILE);

    let failure = refused(&Folders::in_data(data_dir), &launcher(dir.path(), "")).await;

    assert_eq!(failure.reason, Reason::InvalidConfiguration);
    assert!(failure.cause.contains(&path.display().to_string()), "{failure}");
    assert!(
        failure.cause.contains("connections.per_jobs is not a setting"),
        "{failure}"
    );
}

/// A `config.toml` in the home folder that is not TOML is still the file
/// to set aside: the window tells it by the refusal's kind, not by finding
/// the file's path in the reason (A-123), and the reason, shown in full,
/// quotes none of the file.
#[tokio::test(flavor = "multi_thread")]
async fn a_config_file_in_the_home_folder_that_is_not_toml_is_an_invalid_configuration() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = write_config(&data_dir, "[connections]\nper_job = S3NT1NEL S3NT1NEL\n");
    let home = format!("export HOME='{}'", dir.path().display());

    let failure = refused(&Folders::in_data(data_dir), &launcher(dir.path(), &home)).await;

    assert_eq!(failure.reason, Reason::InvalidConfiguration, "{failure}");
    assert!(failure.cause.contains(&path.display().to_string()), "{failure}");
    assert!(!failure.cause.contains("S3NT1NEL"), "{failure}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notice_said_after_the_refusal_is_not_taken_for_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = real(write_config(&data_dir, BAD_FILE));
    let notice = format!(
        "export {NOTICE}='bitwired: notice: /old/config.toml is not read; settings come from /new/config.toml'"
    );

    let failure = refused(&Folders::in_data(data_dir), &launcher(dir.path(), &notice)).await;

    assert_eq!(failure.reason, Reason::InvalidConfiguration);
    let cause = format!("Your settings are invalid: {}", path.display());
    assert!(failure.cause.starts_with(&cause), "{failure}");
    assert!(!failure.cause.contains("notice"), "{failure}");
}

// The refusal names a key longer than the stderr the shell keeps.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_reason_still_offers_to_set_the_file_aside() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = real(write_config(&data_dir, &format!("{} = 2\n", "k".repeat(20_000))));

    let failure = refused(&Folders::in_data(data_dir), &launcher(dir.path(), "")).await;

    assert_eq!(failure.reason, Reason::InvalidConfiguration);
    let cause = format!("Your settings are invalid: {}", path.display());
    assert!(failure.cause.starts_with(&cause), "{failure}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_variable_is_named_and_is_not_a_file_to_set_aside() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    write_config(&data_dir, "");
    let engine = launcher(dir.path(), "export BITWIRE_RETRY_MAX_ATTEMPTS=many");

    let failure = refused(&Folders::in_data(data_dir), &engine).await;

    assert_eq!(failure.reason, Reason::InvalidSettings);
    assert!(failure.cause.contains("BITWIRE_RETRY_MAX_ATTEMPTS"), "{failure}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_policy_the_engine_refuses_is_the_organizations_to_fix_and_says_so() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let policy = dir.path().join("policy.toml");
    std::fs::write(&policy, "[connections]\nper_job = 99\n").expect("write policy");
    let engine = launcher(dir.path(), &format!("export {POLICY}='{}'", policy.display()));

    let failure = refused(&Folders::in_data(data_dir), &engine).await;

    assert_eq!(failure.reason, Reason::InvalidPolicy);
    let prefix = "Your organization's policy for Bitwire can't be applied: ";
    assert!(failure.cause.starts_with(prefix), "{failure}");
    assert!(
        failure.cause.ends_with(". Contact your administrator."),
        "{failure}"
    );
    assert!(failure.cause.contains(&policy.display().to_string()), "{failure}");
    assert!(failure.cause.contains("connections.per_job"), "{failure}");
}

#[tokio::test]
async fn another_exit_is_not_an_invalid_configuration() {
    let dir = tempfile::tempdir().expect("temp dir");

    let failure = refused(&Folders::in_data(dir.path().join("data")), Path::new("false")).await;

    assert_eq!(failure.reason, Reason::Other);
}

#[tokio::test]
async fn a_database_from_a_newer_version_asks_for_an_update_and_no_restart() {
    let dir = tempfile::tempdir().expect("temp dir");
    let script = dir.path().join("engine.sh");
    let text = format!("#!/bin/sh\nexit {}\n", exit::NEWER_DATABASE);
    bw_testkit::executable::write_executable(&script, &text);

    let failure = refused(&Folders::in_data(dir.path().join("data")), &script).await;

    assert_eq!(failure.reason, Reason::NewerData);
    assert_eq!(
        failure.cause,
        "This version is older than your data. Update Bitwire."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn setting_the_file_aside_starts_the_engine_and_keeps_the_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let path = write_config(&data_dir, BAD_FILE);
    let engine = launcher(dir.path(), "");
    let folders = Folders::in_data(data_dir.clone());
    refused(&folders, &engine).await;

    let aside = settings_file::set_aside(&data_dir, "2026-12-21").expect("set aside");
    let (_client, _info) = link::open(&folders, &engine).await.expect("starts on defaults");

    let saved = data_dir.join("config.toml.broken-2026-12-21");
    assert_eq!(aside.saved_name(), "config.toml.broken-2026-12-21");
    assert!(!path.exists());
    assert_eq!(std::fs::read_to_string(saved).expect("saved file"), BAD_FILE);
    link::stop(&data_dir).await.expect("stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_valid_config_file_is_still_read_by_a_normal_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    write_config(&data_dir, "[connections]\nper_job = 3\n");
    let engine = launcher(dir.path(), "");

    let (mut client, _info) = link::open(&Folders::in_data(data_dir.clone()), &engine)
        .await
        .expect("starts");

    assert_eq!(
        client.settings_get().await.expect("settings").connections_per_job,
        3
    );
    link::stop(&data_dir).await.expect("stop");
}

fn split_folders(dir: &Path) -> Folders {
    Folders {
        data: dir.join("data"),
        config: dir.join("config"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_reads_the_file_in_the_config_folder_the_shell_names() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folders = split_folders(dir.path());
    write_config(&folders.config, "[connections]\nper_job = 3\n");
    let engine = launcher(dir.path(), "");

    let (mut client, _info) = link::open(&folders, &engine).await.expect("starts");

    let settings = client.settings_get().await.expect("settings");
    assert_eq!(settings.connections_per_job, 3);
    link::stop(&folders.data).await.expect("stop");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invalid_file_in_the_config_folder_is_named_and_set_aside_there() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folders = split_folders(dir.path());
    let path = write_config(&folders.config, BAD_FILE);
    let engine = launcher(dir.path(), "");

    let failure = refused(&folders, &engine).await;

    assert_eq!(failure.reason, Reason::InvalidConfiguration);
    assert!(failure.cause.contains(&path.display().to_string()), "{failure}");
    let aside = settings_file::set_aside(&folders.config, "2026-12-21").expect("set aside");
    let (_client, _info) = link::open(&folders, &engine).await.expect("starts on defaults");
    let saved = folders.config.join(aside.saved_name());
    assert_eq!(std::fs::read_to_string(saved).expect("saved file"), BAD_FILE);
    assert!(!folders.data.join("config.toml.broken-2026-12-21").exists());
    link::stop(&folders.data).await.expect("stop");
}
