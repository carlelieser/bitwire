//! `bitwire` run in-process against an engine on fakes, one connection
//! per command, as a real run opens one.
#![allow(dead_code, reason = "each test file uses a different part")]

use std::path::PathBuf;
use std::sync::Arc;

use bitwire::{Connect, Console, Failure};
use bw_app::{ConfigFile, Engine, Layers, Ports, Settings};
use bw_core::api::ClientInfo;
use bw_core::ports::{DomainEvent, EventSink, ManagedPolicy};
use bw_rpc::{ServerConfig, serve_connection};
use bw_rpc_client::Client;
use bw_testkit::fakes::{
    FakeNetEnv, FnvVerifier, MemoryCredentials, MemoryProtocol, MemoryState, MemoryStorage, PausedClock,
};
use serde_json::{Map, Value, json};
use tokio::sync::broadcast;

const TOKEN: &str = "0123456789abcdef";
pub const POLICY: &str = "/etc/bitwire/policy.toml";
pub const CONFIG_FILE: &str = "/home/user/config.toml";

struct Broadcast(broadcast::Sender<DomainEvent>);

impl EventSink for Broadcast {
    fn publish(&self, event: DomainEvent) {
        let _ = self.0.send(event);
    }
}

/// What a run printed and ended with.
#[derive(Debug)]
pub struct Ran {
    pub code: u8,
    pub out: String,
    pub err: String,
}

pub struct Server(Arc<ServerConfig>);

impl Server {
    pub async fn start(layers: Layers) -> Self {
        let (sender, _) = broadcast::channel(16);
        let ports = Ports {
            state: Arc::new(MemoryState::default()),
            storage: Arc::new(MemoryStorage::default()),
            protocols: vec![Arc::new(MemoryProtocol::default())],
            clock: Arc::new(PausedClock::default()),
            events: Arc::new(Broadcast(sender.clone())),
            net_env: Arc::new(FakeNetEnv::default()),
            verifiers: vec![Arc::new(FnvVerifier::default())],
            credentials: Arc::new(MemoryCredentials::default()),
        };
        let downloads = if cfg!(windows) {
            r"C:\downloads"
        } else {
            "/downloads"
        };
        let engine = Engine::start(ports, Settings::new(PathBuf::from(downloads)), layers)
            .await
            .expect("engine starts");
        Self(Arc::new(ServerConfig {
            token: TOKEN.into(),
            engine_version: "9.9.9".into(),
            engine,
            events: Arc::new(move || sender.subscribe()),
            shutdown: tokio::sync::watch::Sender::new(false),
        }))
    }

    /// Runs `bitwire` with `args` and returns what it printed.
    pub async fn bitwire(&self, args: &[&str]) -> Ran {
        run_with(args, |_| Connection(self.0.clone())).await
    }
}

struct Connection(Arc<ServerConfig>);

impl Connect for Connection {
    async fn connect(&self) -> Result<Client, Failure> {
        let (client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve_connection(server, self.0.clone()));
        let mut client = Client::over(client);
        let info = ClientInfo {
            name: "test".into(),
            version: "0".into(),
        };
        client.hello(TOKEN, info).await?;
        Ok(client)
    }
}

/// A run whose engine cannot be reached.
pub struct Unreachable;

impl Connect for Unreachable {
    async fn connect(&self) -> Result<Client, Failure> {
        Err(Failure::engine_unavailable())
    }
}

pub async fn run_with<C: Connect>(args: &[&str], connector: impl FnOnce(&bitwire::GlobalArgs) -> C) -> Ran {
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

/// Every layer over the defaults: a file with `retry.cap`, a variable for
/// `connections.global`, a flag for `connections.per_host`, and a policy
/// that fixes `connections.per_job` and names a setting this engine lacks.
pub fn every_layer() -> Layers {
    let Value::Object(file) = json!({ "retry.cap": "10m" }) else {
        unreachable!("an object");
    };
    let Value::Object(policy) = json!({ "connections.per_job": 6, "remote.enabled": false }) else {
        unreachable!("an object");
    };
    Layers {
        file: Some(ConfigFile {
            path: PathBuf::from(CONFIG_FILE),
            values: file,
        }),
        environment: vec![("BITWIRE_CONNECTIONS_GLOBAL".into(), "100".into())],
        flags: vec![("connections.per_host".into(), "20".into())],
        policy: Some(ManagedPolicy {
            origin: POLICY.to_owned(),
            values: policy,
            ..ManagedPolicy::default()
        }),
    }
}

/// The `key = value` lines of a listing, by key.
pub fn pairs(text: &str) -> Map<String, Value> {
    text.lines()
        .filter_map(|line| line.split_once(" = "))
        .map(|(key, value)| (key.trim().to_owned(), Value::from(value)))
        .collect()
}
