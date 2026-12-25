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
