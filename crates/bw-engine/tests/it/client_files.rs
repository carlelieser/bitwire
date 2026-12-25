//! #565, the Architect's ruling on T1336: what the engine leaves for its
//! clients, `rpc.token` and `rpc.endpoint`, dies with it. A clean stop
//! removes both by name before the data folder is let go, so a leaked
//! token dies with the engine; one that can't be removed is logged and
//! the stop goes on. The next start replaces whatever is at either name,
//! a link or a fifo itself, never what a link points to.
#![cfg(unix)]

use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::path::Path;
use std::sync::Arc;

use bw_core::paths;
use bw_engine::{Engine, EngineConfig, NoPolicy};

fn config(data_dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(data_dir.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data_dir.join("downloads");
    config
}

fn client_files(data_dir: &Path) -> [std::path::PathBuf; 2] {
    [paths::token(data_dir), paths::endpoint_record(data_dir)]
}

fn assert_left(data_dir: &Path, left: bool) {
    for file in client_files(data_dir) {
        assert_eq!(file.symlink_metadata().is_ok(), left, "{}", file.display());
    }
}

#[tokio::test]
async fn a_clean_stop_leaves_neither_client_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(config(&data_dir)).await.expect("engine");
    assert_left(&data_dir, true);

    engine.shutdown().await;

    assert_left(&data_dir, false);
}

#[tokio::test]
async fn a_forced_stop_leaves_neither_client_file_either() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(config(&data_dir)).await.expect("engine");

    engine.shutdown_forced().await;

    assert_left(&data_dir, false);
}

/// A name the engine can't unlink, a folder with a file in it, is logged
/// by its name alone, and the stop still ends.
#[tokio::test]
async fn a_client_file_that_cannot_be_removed_is_logged_and_the_stop_goes_on() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let engine = Engine::start(config(&data_dir)).await.expect("engine");
    let mut warnings = engine.warnings();
    let token = paths::token(&data_dir);
    std::fs::remove_file(&token).expect("remove the token");
    std::fs::create_dir(&token).expect("a folder at its name");
    std::fs::write(token.join("kept"), "").expect("a file in it");

    engine.shutdown().await;

    let mut said = Vec::new();
    while let Ok(line) = warnings.try_recv() {
        said.push(line);
    }
    assert!(
        said.iter()
            .any(|line| line.starts_with("client_file_left rpc.token")),
        "{said:?}"
    );
    assert!(
        said.iter()
            .all(|line| !line.contains(&*data_dir.to_string_lossy())),
        "{said:?}"
    );
    assert!(!paths::endpoint_record(&data_dir).exists());
}

/// T1336 at the engine: a token linked to a file outside and a fifo
/// record are replaced by fresh owner-only regular files, and the file the
/// link named is untouched.
#[tokio::test]
async fn a_start_replaces_a_linked_token_and_a_fifo_record_and_leaves_the_target() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    Engine::start(config(&data_dir))
        .await
        .expect("engine")
        .shutdown()
        .await;
    let outside = dir.path().join("outside");
    std::fs::write(&outside, "not the engine's").expect("a file outside");
    std::os::unix::fs::symlink(&outside, paths::token(&data_dir)).expect("link the token");
    let fifo = std::process::Command::new("mkfifo")
        .arg(paths::endpoint_record(&data_dir))
        .status()
        .expect("mkfifo");
    assert!(fifo.success());
    assert!(
        paths::endpoint_record(&data_dir)
            .symlink_metadata()
            .expect("fifo")
            .file_type()
            .is_fifo()
    );

    let engine = Engine::start(config(&data_dir)).await.expect("engine");

    for file in client_files(&data_dir) {
        let metadata = file.symlink_metadata().expect("replaced");
        assert!(metadata.file_type().is_file(), "{}", file.display());
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600, "{}", file.display());
    }
    assert_eq!(
        std::fs::read_to_string(&outside).expect("outside"),
        "not the engine's"
    );
    engine.shutdown().await;
}
