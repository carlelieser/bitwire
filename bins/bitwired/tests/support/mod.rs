//! Runs the real `bitwired` binary in a temporary folder.
#![allow(dead_code, reason = "each test file uses a different part")]

use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use bw_core::api::ClientInfo;
use bw_engine::EngineConfig;
use bw_rpc_client::{Client, read_token};

pub struct Daemon(pub Child);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A config whose data and downloads both live under `dir`.
pub fn config_in(dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(dir.join("data"));
    config.download_dir = dir.join("downloads");
    config
}

pub fn spawn(config: &EngineConfig) -> Child {
    command(config).spawn().expect("spawn bitwired")
}

/// `bitwired` for `config`, to add flags and variables to.
pub fn command(config: &EngineConfig) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_bitwired"));
    command
        .arg("--data-dir")
        .arg(&config.data_dir)
        .arg("--download-dir")
        .arg(&config.download_dir)
        .args(["--config-dir"])
        .arg(&config.config_dir)
        .stderr(Stdio::piped());
    command
}

/// The exit code and stderr of `child`; fails the test if it keeps running.
pub fn exit_within(mut child: Child, limit: Duration) -> (Option<i32>, String) {
    let deadline = Instant::now() + limit;
    while child.try_wait().expect("poll child").is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("bitwired kept running");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let output = child.wait_with_output().expect("collect output");
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

pub fn client_info() -> ClientInfo {
    ClientInfo {
        name: "boot-test".into(),
        version: "0".into(),
    }
}

/// Connects once the engine is up and its token is written.
pub async fn connect(config: &EngineConfig) -> (Client, String) {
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
