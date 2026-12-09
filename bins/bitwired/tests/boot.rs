//! Starts the real `bitwired` binary and talks to it over local IPC.

mod support;

use std::time::Duration;

use bw_core::api::{ErrorKind, Scope};
use bw_rpc_client::{ClientError, read_token};
use support::{Daemon, client_info, connect, exit_within, spawn};

#[tokio::test]
async fn bitwired_answers_hello_with_its_token() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let _daemon = Daemon(spawn(&config));

    let (mut client, token) = connect(&config).await;
    let hello = client.hello(&token, client_info()).await.expect("hello");

    assert_eq!((hello.version, hello.scope), (1, Scope::Admin));
    assert_eq!(hello.engine, env!("CARGO_PKG_VERSION"));
    assert!(
        config.data_dir.join("bitwire.db").exists(),
        "database not created"
    );
}

#[tokio::test]
async fn bitwired_refuses_a_wrong_token() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let _daemon = Daemon(spawn(&config));

    let (mut client, _) = connect(&config).await;
    let error = client
        .hello("not-the-token", client_info())
        .await
        .expect_err("wrong token");

    assert!(
        matches!(error, ClientError::Rpc(ref rpc) if rpc.kind() == Some(ErrorKind::Unauthorized)),
        "{error}"
    );
}

#[tokio::test]
async fn a_second_engine_on_the_same_data_dir_refuses_to_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let _daemon = Daemon(spawn(&config));
    let (_client, token) = connect(&config).await;

    let (status, stderr) = exit_within(spawn(&config), Duration::from_secs(20));

    assert_eq!(status, Some(3));
    assert!(stderr.contains("already running"), "{stderr}");
    assert_eq!(
        read_token(&config.data_dir).expect("token"),
        token,
        "the second engine rotated the token"
    );
}

#[tokio::test]
async fn engine_shutdown_stops_bitwired_cleanly() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let child = spawn(&config);
    let (mut client, token) = connect(&config).await;
    client.hello(&token, client_info()).await.expect("hello");

    client.engine_shutdown().await.expect("engine.shutdown");

    let (status, stderr) = exit_within(child, Duration::from_secs(20));
    assert_eq!(status, Some(0), "{stderr}");
}

#[cfg(unix)]
#[test]
fn token_and_socket_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let dir = tempfile::tempdir().expect("temp dir");
    let config = support::config_in(dir.path());
    let _daemon = Daemon(spawn(&config));
    runtime.block_on(connect(&config));
    let mode = |path: &Path| std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777;

    assert_eq!(mode(&config.data_dir.join("rpc.token")), 0o600);
    let bw_core::paths::Endpoint::Socket(socket) = &config.endpoint else {
        panic!("socket")
    };
    assert_eq!(mode(socket), 0o600);
}
