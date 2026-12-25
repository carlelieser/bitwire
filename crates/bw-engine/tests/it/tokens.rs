//! What a start leaves for its clients (ARCHITECTURE §9.1): `rpc.token`
//! and `rpc.capture.token`, two different secrets, owner-only, each
//! replaced by the next start.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_core::paths;
use bw_engine::{Engine, EngineConfig, NoPolicy};

fn config(data_dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(data_dir.to_owned()).with_policy(Arc::new(NoPolicy));
    config.download_dir = data_dir.join("downloads");
    config
}

fn files(data_dir: &Path) -> [PathBuf; 2] {
    [paths::token(data_dir), paths::capture_token(data_dir)]
}

/// The two tokens one start of the engine wrote.
async fn one_start(data_dir: &Path) -> [String; 2] {
    let engine = Engine::start(config(data_dir)).await.expect("engine");
    let tokens = files(data_dir).map(|file| {
        assert!(file.is_file(), "no {}", file.display());
        std::fs::read_to_string(file).expect("a token")
    });
    engine.shutdown().await;
    tokens
}

fn is_secret(token: &str) -> bool {
    let is_hex = token.bytes().all(|byte| byte.is_ascii_hexdigit());
    token.len() == 64 && is_hex
}

#[tokio::test(start_paused = true)]
async fn each_start_writes_two_different_tokens_and_the_next_replaces_both() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");

    let [session, capture] = one_start(&data_dir).await;
    let [next_session, next_capture] = one_start(&data_dir).await;

    assert!(is_secret(&capture), "{capture:?}");
    assert!(is_secret(&session));
    assert_ne!(session, capture, "one secret in both files");
    assert_ne!(next_session, session, "the session token was kept");
    assert_ne!(next_capture, capture, "the capture token was kept");
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn both_tokens_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");

    let engine = Engine::start(config(&data_dir)).await.expect("engine");

    for file in files(&data_dir) {
        assert!(file.is_file(), "no {}", file.display());
        let mode = std::fs::metadata(&file).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{}", file.display());
    }
    engine.shutdown().await;
}

/// Makes `path` a folder, which neither a token nor a socket can replace.
#[cfg(unix)]
fn block(path: &Path) {
    std::fs::create_dir_all(path).expect("a folder in the way");
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_capture_token_that_cannot_be_written_stops_the_start_before_it_listens() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    let config = config(&data_dir);
    let bw_core::paths::Endpoint::Socket(socket) = config.endpoint().clone() else {
        panic!("a socket on Unix");
    };
    assert!(socket.starts_with(&data_dir), "{}", socket.display());
    block(&paths::capture_token(&data_dir));
    block(&socket);

    let refused = Engine::start(config).await.err().expect("the start went on");

    let said = refused.to_string();
    assert!(said.contains(paths::CAPTURE_TOKEN), "{said}");
    assert!(
        !paths::endpoint_record(&data_dir).exists(),
        "an endpoint was recorded"
    );
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn token_files_others_could_read_end_owner_only_with_new_tokens() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let data_dir = dir.path().join("data");
    std::fs::create_dir_all(&data_dir).expect("data folder");
    for file in files(&data_dir) {
        std::fs::write(&file, "old").expect("an old token");
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).expect("mode");
    }

    let tokens = one_start(&data_dir).await;

    assert!(!tokens.contains(&"old".to_owned()), "a token was kept");
    for file in files(&data_dir) {
        let mode = std::fs::metadata(&file).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{}", file.display());
    }
}
