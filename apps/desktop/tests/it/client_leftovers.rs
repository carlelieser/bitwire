#![cfg(unix)]
//! #565, the Architect's ruling on T1336: a client file the shell refuses,
//! `rpc.token` or `rpc.endpoint`, is a leftover once no engine holds the
//! data folder's lock, so Restart engine starts the engine, whose start
//! replaces both files. While an engine holds the lock, the 81 stands.
//! The shell never removes a client file. The stand-in is this test binary
//! run as `engine`: it starts the real engine library.

use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bitwire_desktop::link::{self, Folders, Reason};
use bw_core::exit::{Refusal, Refused};
use bw_core::paths;
use bw_engine::{Engine, EngineConfig, NoPolicy};

const DATA_DIR: &str = "BITWIRE_TEST_LEFTOVERS_DATA_DIR";

#[test]
#[ignore = "run by the tests below as a process of its own"]
fn engine() {
    let Some(data_dir) = std::env::var_os(DATA_DIR) else {
        return;
    };
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    runtime.block_on(async {
        let config = EngineConfig::for_data_dir(data_dir.into()).with_policy(Arc::new(NoPolicy));
        match Engine::start(config).await {
            Ok(engine) => {
                engine.stop_requested().await;
                engine.shutdown().await;
            }
            Err(error) => {
                eprintln!("{}", error.refused().line());
                std::process::exit(i32::from(error.exit_code()));
            }
        }
    });
}

/// A launcher the shell runs as `<launcher> --data-dir <dir> --config-dir <dir>`.
fn launcher(dir: &Path) -> PathBuf {
    let script = dir.join("engine.sh");
    let text = format!(
        "#!/bin/sh\n{DATA_DIR}=\"$2\" exec '{}' --exact {} --ignored --test-threads=1 --nocapture\n",
        std::env::current_exe().expect("this test binary").display(),
        bw_testkit::executable::test_name(module_path!(), "engine"),
    );
    bw_testkit::executable::write_executable(&script, &text);
    script
}

/// The data folder as an engine left it, with `rpc.token` a link to a file
/// outside and `rpc.endpoint` a fifo; the file outside.
async fn planted(dir: &Path) -> (PathBuf, PathBuf) {
    let data_dir = dir.join("data");
    let config = EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
    Engine::start(config).await.expect("engine").shutdown().await;
    let outside = dir.join("outside");
    std::fs::write(&outside, "not the engine's").expect("a file outside");
    let token = paths::token(&data_dir);
    drop(std::fs::remove_file(&token));
    std::os::unix::fs::symlink(&outside, &token).expect("link the token");
    make_fifo(&paths::endpoint_record(&data_dir));
    (data_dir, outside)
}

fn make_fifo(path: &Path) {
    drop(std::fs::remove_file(path));
    let made = std::process::Command::new("mkfifo")
        .arg(path)
        .status()
        .expect("mkfifo");
    assert!(made.success());
}

fn is_fifo(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.file_type().is_fifo())
}

/// The Architect's first test: the lock is free, Restart engine is
/// pressed, the engine starts, and both files are fresh, owner-only and
/// regular; the file the link named is untouched.
#[tokio::test(flavor = "multi_thread")]
async fn with_the_lock_free_restart_engine_starts_the_engine_and_it_replaces_both_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (data_dir, outside) = planted(dir.path()).await;
    let folders = Folders::in_data(data_dir.clone());
    let engine = launcher(dir.path());

    link::stop_owned(&data_dir, &engine, None)
        .await
        .expect("nothing to stop");
    let opened = link::open_owned(&folders, &engine).await;

    let (_client, info, process) = opened.expect("a working session");
    assert_eq!(info.api_version, 1);
    for file in [paths::token(&data_dir), paths::endpoint_record(&data_dir)] {
        let metadata = file.symlink_metadata().expect("replaced");
        assert!(metadata.file_type().is_file(), "{}", file.display());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600, "{}", file.display());
    }
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "not the engine's"
    );
    let mut process = process.expect("the engine this start began");
    link::stop_owned(&data_dir, &engine, Some(&mut process))
        .await
        .expect("stopped");
}

/// The Architect's second test: an engine holds the lock, so the refused
/// file beside it is no leftover. The 81 stands, nothing is started, and
/// nothing is removed.
#[tokio::test(flavor = "multi_thread")]
async fn with_an_engine_holding_the_lock_the_81_stands_and_nothing_is_started_or_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let config = EngineConfig::for_data_dir(data_dir.clone()).with_policy(Arc::new(NoPolicy));
    let running = Engine::start(config).await.expect("engine");
    let token = std::fs::read_to_string(paths::token(&data_dir)).expect("the token");
    make_fifo(&paths::endpoint_record(&data_dir));
    let started = dir.path().join("started");
    let script = dir.path().join("engine.sh");
    let text = format!("#!/bin/sh\ntouch '{}'\nexec sleep 600\n", started.display());
    bw_testkit::executable::write_executable(&script, &text);

    let failure = link::open_owned(&Folders::in_data(data_dir.clone()), &script)
        .await
        .map(|(_, info, _)| info)
        .expect_err("the 81 stands");

    assert!(failure.cause.contains("its rpc.endpoint is refused"), "{failure}");
    assert_eq!(failure.reason, Reason::Other);
    assert!(!started.exists(), "an engine was started beside a live one");
    assert!(
        is_fifo(&paths::endpoint_record(&data_dir)),
        "the shell removed the record"
    );
    assert_eq!(
        std::fs::read_to_string(paths::token(&data_dir)).expect("the token"),
        token
    );
    running.shutdown().await;
}

/// The Architect's third point: once the lock is free the engine is
/// started, and when its own start refuses the data folder, Start failed
/// gives that refusal, not the client file's; the shell removes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn an_engine_that_refuses_its_folder_is_shown_by_that_refusal_and_nothing_is_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (data_dir, outside) = planted(dir.path()).await;
    let refused = Refused::new(
        Some(Refusal::DataFolderUnkept),
        "its drive can't keep it private to this account",
    );
    let said = dir.path().join("said");
    std::fs::write(&said, format!("{}\n", refused.line())).expect("the engine's line");
    let script = dir.path().join("unkept.sh");
    let text = format!("#!/bin/sh\ncat '{}' >&2\nexit 82\n", said.display());
    bw_testkit::executable::write_executable(&script, &text);
    let folders = Folders::in_data(data_dir.clone());

    let failure = link::open_owned(&folders, &script)
        .await
        .map(|(_, info, _)| info)
        .expect_err("the engine refuses its folder");

    let sentence = refused
        .sentence(&folders.data, &folders.config_file())
        .expect("a sentence");
    assert_eq!(failure.cause, sentence);
    assert!(
        is_fifo(&paths::endpoint_record(&data_dir)),
        "the shell removed the record"
    );
    let token = paths::token(&data_dir).symlink_metadata().expect("the link");
    assert!(token.file_type().is_symlink(), "the shell removed the token");
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "not the engine's"
    );
}
