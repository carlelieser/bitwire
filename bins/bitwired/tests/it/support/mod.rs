//! Runs the real `bitwired` binary in a temporary folder.

pub mod plugin;

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use bw_core::api::ClientInfo;
use bw_core::ports::PolicyPort;
use bw_engine::{EngineConfig, OsPolicy};
use bw_rpc_client::{Client, read_token};

/// The line `bitwired` prints once it listens.
const LISTENING: &str = "bitwired: listening on ";

/// A running `bitwired`, killed when dropped.
pub struct Daemon {
    pub child: Child,
    /// What it said on stderr until it listened.
    pub said: String,
}

impl Daemon {
    /// Starts `command` and returns once it says it listens.
    pub fn start(command: &mut Command) -> Self {
        let mut child = command.spawn().expect("spawn bitwired");
        let said = listening(&mut child);
        Self { child, said }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Reads stderr a byte at a time up to the listening line, so nothing
/// after it is taken from the pipe.
fn listening(child: &mut Child) -> String {
    let mut stderr = child.stderr.take().expect("piped stderr");
    let mut said = Vec::new();
    let mut line_start = 0;
    let mut byte = [0];
    loop {
        let read = stderr.read(&mut byte).expect("read stderr");
        let text = String::from_utf8_lossy(&said);
        assert!(read == 1, "bitwired ended before it listened: {text}");
        said.push(byte[0]);
        if byte[0] != b'\n' {
            continue;
        }
        if said[line_start..].starts_with(LISTENING.as_bytes()) {
            break;
        }
        line_start = said.len();
    }
    child.stderr = Some(stderr);
    String::from_utf8_lossy(&said).into_owned()
}

/// A config whose data and downloads both live under `dir`.
pub fn config_in(dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_data_dir(dir.join("data"));
    config.download_dir = dir.join("downloads");
    config
}

/// As [`config_in`], with `config.toml` read from `dir/config`.
pub fn config_apart(dir: &Path) -> EngineConfig {
    let mut config = EngineConfig::for_folders(dir.join("data"), dir.join("config"));
    config.download_dir = dir.join("downloads");
    config
}

/// `bitwired` for `config`, once it listens.
pub fn spawn(config: &EngineConfig) -> Daemon {
    Daemon::start(&mut command(config))
}

/// Stops a test that starts the real `bitwired` on a machine with a managed
/// policy: the binary reads the machine's, and these tests assume there is
/// none.
pub fn require_unmanaged(policy: &dyn PolicyPort) {
    let found = match policy.read() {
        Ok(None) => return,
        Ok(Some(found)) => found.origin,
        Err(error) => error.origin,
    };
    panic!(
        "this machine has a managed policy at {found}; tests that start the real bitwired \
         read it and would not see their own settings. Run them on a machine without one."
    );
}

/// `bitwired` for `config`, to add flags and variables to.
pub fn command(config: &EngineConfig) -> Command {
    require_unmanaged(&OsPolicy::system());
    let mut command = Command::new(env!("CARGO_BIN_EXE_bitwired"));
    command
        .arg("--data-dir")
        .arg(config.data_dir())
        .arg("--download-dir")
        .arg(&config.download_dir)
        .args(["--config-dir"])
        .arg(config.config_dir())
        .stderr(Stdio::piped());
    command
}

/// The exit code and the rest of stderr of `child`, once it exits.
pub fn exit(child: &mut Child) -> (Option<i32>, String) {
    let mut said = String::new();
    let mut stderr = child.stderr.take().expect("piped stderr");
    stderr.read_to_string(&mut said).expect("read stderr");
    let status = child.wait().expect("wait for bitwired");
    (status.code(), said)
}

pub fn client_info() -> ClientInfo {
    ClientInfo {
        name: "boot-test".into(),
        version: "0".into(),
    }
}

/// Connects to an engine that listens, so its token is written.
pub async fn connect(config: &EngineConfig) -> (Client, String) {
    let token = read_token(config.data_dir()).expect("token");
    let endpoint = bw_rpc_client::location::endpoint(config.data_dir()).expect("the record read");
    let client = Client::connect(&endpoint).await.expect("connect");
    (client, token)
}
