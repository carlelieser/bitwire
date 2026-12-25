//! `bitwire` run in-process against a real engine on a temporary data
//! folder, one connection per command, as a real run opens one.

use std::sync::Arc;

#[cfg(unix)]
pub mod adding;
#[cfg(unix)]
pub mod changes;
#[cfg(unix)]
pub mod changing;
#[cfg(unix)]
pub mod fake;
pub mod launcher;
#[cfg(unix)]
pub mod library;
pub mod schema;
#[cfg(unix)]
pub mod settings_fake;

use bitwire::{Connect, Console, Failure, GlobalArgs, LocalEngine, Session, Terminal, Terminals};
use bw_core::location::{Surroundings, locate};
use bw_core::ports::{StatePort, StateWrite};
use bw_engine::{Engine, EngineConfig, NoPolicy, SqliteStore, TomlPolicy};
use tempfile::TempDir;

/// What a run printed and ended with.
#[derive(Debug)]
pub struct Ran {
    pub code: u8,
    pub out: String,
    pub err: String,
}

/// The layers over the defaults an engine starts with.
#[derive(Default)]
pub struct Setup {
    /// `config.toml`.
    pub file: &'static str,
    pub environment: &'static [(&'static str, &'static str)],
    pub flags: &'static [(&'static str, &'static str)],
    /// The managed policy file.
    pub policy: Option<&'static str>,
    /// Listens on a socket outside the data folder, as an engine started
    /// with `XDG_RUNTIME_DIR` does, where a client without it does not look.
    pub is_listening_elsewhere: bool,
}

impl Setup {
    /// Every layer: a file with `retry.cap`, a variable for
    /// `connections.global`, a flag for `connections.per_host`, and a
    /// policy that fixes `connections.per_job` and names a setting this
    /// engine lacks.
    pub fn every_layer() -> Self {
        Self {
            file: "[retry]\ncap = \"10m\"\n",
            environment: &[("BITWIRE_CONNECTIONS_GLOBAL", "100")],
            flags: &[("connections.per_host", "20")],
            policy: Some("[connections]\nper_job = 6\n\n[remote]\nenabled = false\n"),
            is_listening_elsewhere: false,
        }
    }
}

pub struct Running {
    engine: Engine,
    dir: TempDir,
}

impl Running {
    pub async fn start(setup: Setup) -> Self {
        Self::start_with(setup, Vec::new()).await
    }

    /// Starts an engine whose database already holds `writes`.
    pub async fn start_with(setup: Setup, writes: Vec<StateWrite>) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).expect("create data dir");
        std::fs::write(data.join("config.toml"), setup.file).expect("write config.toml");
        seed(&data, writes).await;
        let surroundings = Surroundings {
            listening: setup.is_listening_elsewhere.then(|| elsewhere(dir.path())),
            ..Surroundings::default()
        };
        let location = locate(&surroundings, Some(&data)).expect("a location");
        let mut config = EngineConfig::at(location);
        config.download_dir = dir.path().join("downloads");
        config.environment = setup
            .environment
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).into()))
            .collect();
        config.settings_flags = setup
            .flags
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        config = match setup.policy {
            Some(text) => {
                let path = dir.path().join("policy.toml");
                std::fs::write(&path, text).expect("write policy.toml");
                config.with_policy(Arc::new(TomlPolicy::new(path)))
            }
            None => config.with_policy(Arc::new(NoPolicy)),
        };
        let engine = Engine::start(config).await.expect("engine starts");
        Self { engine, dir }
    }

    /// The settings file by its real path, the one the engine reads it by
    /// when the config folder is the data folder.
    pub fn config_file(&self) -> String {
        std::fs::canonicalize(self.dir.path().join("data"))
            .expect("the data folder's real path")
            .join("config.toml")
            .display()
            .to_string()
    }

    pub fn data_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("data")
    }

    pub fn policy_file(&self) -> String {
        self.dir.path().join("policy.toml").display().to_string()
    }

    /// Runs `bitwire` with `args` against this engine.
    pub async fn bitwire(&self, args: &[&str]) -> Ran {
        let data = self.dir.path().join("data");
        let data = data.to_str().expect("UTF-8");
        let args: Vec<&str> = args
            .iter()
            .copied()
            .chain(["--no-spawn", "--data-dir", data])
            .collect();
        run_with(&args, LocalEngine::new).await
    }

    /// `settings.get`'s answer as the engine sends it.
    pub async fn settings_get(&self) -> serde_json::Value {
        let data = self.data_dir();
        let endpoint = bw_rpc_client::location::endpoint(&data).expect("the record read");
        let mut client = bw_rpc_client::Client::connect(&endpoint).await.expect("connect");
        let token = bw_rpc_client::read_token(&data).expect("token");
        let me = bw_core::api::ClientInfo {
            name: "test".into(),
            version: "0".into(),
        };
        client.hello(&token, me).await.expect("hello");
        client
            .call("settings.get", serde_json::Value::Null)
            .await
            .expect("settings.get")
    }

    pub async fn stop(self) {
        self.engine.shutdown().await;
    }
}

#[cfg(unix)]
fn elsewhere(dir: &std::path::Path) -> bw_core::paths::Endpoint {
    bw_core::paths::Endpoint::Socket(dir.join("run").join("rpc.sock"))
}

#[cfg(windows)]
fn elsewhere(dir: &std::path::Path) -> bw_core::paths::Endpoint {
    let name = dir.file_name().expect("a temp folder name").to_string_lossy();
    bw_core::paths::Endpoint::Pipe(format!(r"\\.\pipe\bitwire-test-{name}"))
}

/// A run whose engine cannot be reached.
pub struct Unreachable;

impl Connect for Unreachable {
    async fn connect(&self) -> Result<Session, Failure> {
        Err(Failure::engine_unavailable())
    }
}

async fn seed(data: &std::path::Path, writes: Vec<StateWrite>) {
    if writes.is_empty() {
        return;
    }
    let store = SqliteStore::open(&bw_core::paths::database(data)).expect("open the database");
    store.commit(writes).await.expect("seed the database");
}

pub async fn run_with<C: Connect>(args: &[&str], connector: impl FnOnce(&GlobalArgs) -> C) -> Ran {
    run_on(args, Terminal::default(), connector).await
}

/// A run whose stdout is `terminal`.
pub async fn run_on<C: Connect>(
    args: &[&str],
    terminal: Terminal,
    connector: impl FnOnce(&GlobalArgs) -> C,
) -> Ran {
    run_answering(args, (terminal, None), connector).await
}

/// A run whose stdout is `terminal`, and whose person types `answers` when
/// there are some.
pub async fn run_answering<C: Connect>(
    args: &[&str],
    (terminal, answers): (Terminal, Option<&str>),
    connector: impl FnOnce(&GlobalArgs) -> C,
) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut typed = std::io::Cursor::new(answers.unwrap_or_default().to_owned());
    let code = {
        let mut console = Console::new(&mut out, &mut err).with_terminal(terminal);
        if answers.is_some() {
            console = console.with_answers(&mut typed);
        }
        let args = std::iter::once("bitwire")
            .chain(args.iter().copied())
            .map(Into::into);
        bitwire::run(args, &mut console, connector).await
    };
    Ran {
        code,
        out: String::from_utf8(out).expect("UTF-8"),
        err: String::from_utf8(err).expect("UTF-8"),
    }
}

/// A run whose console asks as the production one does: on `answers`, what
/// the person types, only when `terminals` says one is there to answer.
pub async fn run_asking<C: Connect>(
    args: &[&str],
    terminals: Terminals,
    answers: &str,
    connector: impl FnOnce(&GlobalArgs) -> C,
) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut typed = std::io::Cursor::new(answers.to_owned());
    let code = {
        let mut console = Console::new(&mut out, &mut err).asking(terminals, &mut typed);
        let args = std::iter::once("bitwire")
            .chain(args.iter().copied())
            .map(Into::into);
        bitwire::run(args, &mut console, connector).await
    };
    Ran {
        code,
        out: String::from_utf8(out).expect("UTF-8"),
        err: String::from_utf8(err).expect("UTF-8"),
    }
}

/// A run whose home folder is `home`.
pub async fn run_with_home<C: Connect>(
    args: &[&str],
    home: bitwire::Home,
    connector: impl FnOnce(&GlobalArgs) -> C,
) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = {
        let mut console = Console::new(&mut out, &mut err).with_home(home);
        let args = std::iter::once("bitwire")
            .chain(args.iter().copied())
            .map(Into::into);
        bitwire::run(args, &mut console, connector).await
    };
    Ran {
        code,
        out: String::from_utf8(out).expect("UTF-8"),
        err: String::from_utf8(err).expect("UTF-8"),
    }
}

/// A random source that always fails.
struct NoRandom;

impl bitwire::KeySource for NoRandom {
    fn fill(&mut self, _: &mut [u8]) -> Result<(), String> {
        Err("no random source".to_owned())
    }
}

/// A run whose random source fails, so no add key can be made.
pub async fn run_without_keys<C: Connect>(args: &[&str], connector: impl FnOnce(&GlobalArgs) -> C) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut keys = NoRandom;
    let code = {
        let mut console = Console::new(&mut out, &mut err).with_keys(&mut keys);
        let args = std::iter::once("bitwire")
            .chain(args.iter().copied())
            .map(Into::into);
        bitwire::run(args, &mut console, connector).await
    };
    Ran {
        code,
        out: String::from_utf8(out).expect("UTF-8"),
        err: String::from_utf8(err).expect("UTF-8"),
    }
}

/// The `key = value` lines of a listing, by key.
pub fn pairs(text: &str) -> serde_json::Map<String, serde_json::Value> {
    text.lines()
        .filter_map(|line| line.split_once(" = "))
        .map(|(key, value)| (key.trim().to_owned(), value.into()))
        .collect()
}
