//! The capture token (ARCHITECTURE §9.1, A-102 A3): it opens a session of
//! the `capture` scope alone, a restart replaces it so the old one is
//! refused, and it is written nowhere but its own file.

use std::path::Path;

use bw_core::api::{ErrorKind, Scope};
use bw_core::paths;
use bw_engine::EngineConfig;
use bw_rpc_client::{Client, ClientError, read_capture_token, read_token};

use crate::support::{self, Daemon, client_info, exit, spawn};

async fn client(config: &EngineConfig) -> Client {
    let endpoint = bw_rpc_client::location::endpoint(config.data_dir()).expect("the record read");
    Client::connect(&endpoint).await.expect("connect")
}

/// Asks the engine to stop over a session of its own, and gives what it
/// said on stderr from its start to its exit.
async fn stopped(config: &EngineConfig, mut daemon: Daemon) -> String {
    let mut admin = client(config).await;
    let token = read_token(config.data_dir()).expect("session token");
    admin.hello(&token, client_info()).await.expect("hello");
    admin.engine_shutdown().await.expect("engine.shutdown");
    let (status, rest) = exit(&mut daemon.child);
    assert_eq!(status, Some(0), "{rest}");
    format!("{}{rest}", daemon.said)
}

fn is_unauthorized(refused: &ClientError) -> bool {
    matches!(refused, ClientError::Rpc(rpc) if rpc.kind() == Some(ErrorKind::Unauthorized))
}

/// The files under `folder` whose bytes hold `needle`.
fn holding(folder: &Path, needle: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(holding(&path, needle));
        }
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).expect("a file");
        if bytes
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
        {
            found.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    found
}

#[tokio::test]
async fn after_a_restart_the_new_capture_token_works_and_the_old_one_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let first = spawn(&config);
    let old = read_capture_token(config.data_dir()).expect("capture token");
    let opened = client(&config)
        .await
        .hello_scoped(&old, client_info(), Scope::Capture)
        .await;
    assert_eq!(opened.expect("hello").scope, Scope::Capture);
    stopped(&config, first).await;

    let _second = spawn(&config);
    let new = read_capture_token(config.data_dir()).expect("capture token");
    let refused = client(&config).await.hello(&old, client_info()).await;
    let opened = client(&config).await.hello(&new, client_info()).await;

    assert_ne!(new, old, "the capture token was kept");
    let refused = refused.expect_err("the old token opened a session");
    assert!(is_unauthorized(&refused), "{refused}");
    assert_eq!(opened.expect("hello").scope, Scope::Capture);
}

#[tokio::test]
async fn neither_token_is_written_anywhere_but_its_own_file() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let daemon = spawn(&config);
    let capture = read_capture_token(config.data_dir()).expect("capture token");
    let session = read_token(config.data_dir()).expect("session token");
    let mut captured = client(&config).await;
    captured.hello(&capture, client_info()).await.expect("hello");
    let forbidden = captured
        .engine_shutdown()
        .await
        .expect_err("capture stopped the engine");
    let cut = &capture[..capture.len() - 1];
    let refused = client(&config).await.hello(cut, client_info()).await;
    let refused = refused.expect_err("a cut token opened a session").to_string();
    let tokens = [
        (capture.as_str(), paths::CAPTURE_TOKEN),
        (session.as_str(), paths::TOKEN),
    ];
    for (token, file) in tokens {
        assert_eq!(holding(dir.path(), token), [file]);
    }

    let said = stopped(&config, daemon).await;

    let texts = [said, refused, forbidden.to_string()];
    for (token, _) in tokens {
        assert!(holding(dir.path(), token).is_empty(), "a token was left");
        let written = texts
            .iter()
            .find(|text| text.contains(token) || text.contains(cut));
        assert_eq!(written, None, "a token is written");
    }
}
