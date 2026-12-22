//! `bitwire` run in-process against a real engine on a temporary data
//! folder, one connection per command, as a real run opens one.
#![allow(dead_code, reason = "each test file uses a different part")]

use std::sync::Arc;

use bitwire::{Connect, Console, Failure, GlobalArgs, LocalEngine};
use bw_engine::{Engine, EngineConfig, NoPolicy, TomlPolicy};
use bw_rpc_client::Client;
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
        }
    }
}

pub struct Running {
    engine: Engine,
    dir: TempDir,
}

impl Running {
    pub async fn start(setup: Setup) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).expect("create data dir");
        std::fs::write(data.join("config.toml"), setup.file).expect("write config.toml");
        let mut config = EngineConfig::for_data_dir(data);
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

    pub fn config_file(&self) -> String {
        self.dir
            .path()
            .join("data")
            .join("config.toml")
            .display()
            .to_string()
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

    pub async fn stop(self) {
        self.engine.shutdown().await;
    }
}

/// A run whose engine cannot be reached.
pub struct Unreachable;

impl Connect for Unreachable {
    async fn connect(&self) -> Result<Client, Failure> {
        Err(Failure::engine_unavailable())
    }
}

pub async fn run_with<C: Connect>(args: &[&str], connector: impl FnOnce(&GlobalArgs) -> C) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = {
        let mut console = Console::new(&mut out, &mut err);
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
