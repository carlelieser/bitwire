//! Starts the real `bitwired` binary and talks to it over local IPC.

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use bw_core::api::{ClientInfo, ErrorKind, Scope};
use bw_engine::EngineConfig;
use bw_rpc_client::{Client, ClientError, read_token};

struct Daemon(Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn(data_dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_bitwired"))
        .arg("--data-dir")
        .arg(data_dir)
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bitwired")
}

/// The exit code and stderr of `child`; fails the test if it keeps running.
fn exit_within(mut child: Child, limit: Duration) -> (Option<i32>, String) {
    let deadline = Instant::now() + limit;
    while child.try_wait().expect("poll child").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the second bitwired kept running");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let output = child.wait_with_output().expect("collect output");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn client_info() -> ClientInfo {
    ClientInfo {
        name: "boot-test".into(),
        version: "0".into(),
    }
}

/// Connects once the engine is up and its token is written.
async fn connect(config: &EngineConfig) -> (Client, String) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let (Ok(token), Ok(client)) = (
            read_token(&config.data_dir),
            Client::connect(&config.endpoint).await,
        ) {
            return (client, token);
        }
        assert!(Instant::now() < deadline, "bitwired did not start listening");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn bitwired_answers_hello_with_its_token() {
    let dir = tempfile::tempdir().expect("temp dir");
    let config = EngineConfig::for_data_dir(dir.path().join("data"));
    let _daemon = Daemon(spawn(&config.data_dir));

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
    let config = EngineConfig::for_data_dir(dir.path().join("data"));
    let _daemon = Daemon(spawn(&config.data_dir));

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
    let config = EngineConfig::for_data_dir(dir.path().join("data"));
    let _daemon = Daemon(spawn(&config.data_dir));
    let (_client, token) = connect(&config).await;

    let (status, stderr) = exit_within(spawn(&config.data_dir), Duration::from_secs(20));

    assert_eq!(status, Some(3));
    assert!(stderr.contains("already running"), "{stderr}");
    assert_eq!(
        read_token(&config.data_dir).expect("token"),
        token,
        "the second engine rotated the token"
    );
}

#[cfg(unix)]
#[test]
fn token_and_socket_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let dir = tempfile::tempdir().expect("temp dir");
    let config = EngineConfig::for_data_dir(dir.path().join("data"));
    let _daemon = Daemon(spawn(&config.data_dir));
    runtime.block_on(connect(&config));
    let mode = |path: &Path| std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777;

    assert_eq!(mode(&config.data_dir.join("rpc.token")), 0o600);
    let bw_core::paths::Endpoint::Socket(socket) = &config.endpoint else {
        panic!("socket")
    };
    assert_eq!(mode(socket), 0o600);
}
