//! The engine's local RPC as `xtask bench` speaks it, by hand, since xtask
//! depends on no workspace crate: JSON-RPC 2.0 messages, each after its
//! length in 4 big-endian bytes, over the engine's Unix socket
//! (ARCHITECTURE §9). Only `api.hello`, `job.add` and `job.get`.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use serde_json::{Value, json};

/// A connection that has said hello.
pub struct Rpc {
    stream: UnixStream,
    last_id: u64,
}

/// A job as `job.get` reports it, in the parts a run reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub state: String,
    pub completed_bytes: u64,
}

impl Rpc {
    /// Connects to `socket` and says hello with the session `token`.
    pub fn connect(socket: &Path, token: &str) -> Result<Self, String> {
        let stream = UnixStream::connect(socket)
            .map_err(|error| format!("connect to {}: {error}", socket.display()))?;
        let mut rpc = Self { stream, last_id: 0 };
        let client = json!({ "name": "xtask-bench", "version": env!("CARGO_PKG_VERSION") });
        rpc.call(
            "api.hello",
            json!({ "client": client, "token": token, "versions": [1] }),
        )?;
        Ok(rpc)
    }

    /// Adds one job for `entry` (an `AddEntry`) with `options`; its id.
    pub fn add(&mut self, entry: Value, options: Value) -> Result<String, String> {
        let added = self.call("job.add", json!({ "inputs": [entry], "options": options }))?;
        let id = added["ids"][0].as_str();
        id.map(str::to_owned)
            .ok_or_else(|| format!("job.add added nothing: {added}"))
    }

    pub fn job(&mut self, id: &str) -> Result<Job, String> {
        let job = self.call("job.get", json!({ "id": id }))?;
        let state = job["state"].as_str().map(str::to_owned);
        let completed_bytes = job["completedBytes"].as_u64();
        state
            .zip(completed_bytes)
            .map(|(state, completed_bytes)| Job {
                state,
                completed_bytes,
            })
            .ok_or_else(|| format!("job.get {id}: no state or completedBytes in {job}"))
    }

    /// The result of `method`, skipping any notification sent before it.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.last_id += 1;
        let id = self.last_id;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let failed = |error: std::io::Error| format!("{method}: {error}");
        self.send(&request).map_err(failed)?;
        loop {
            let reply = self.receive().map_err(failed)?;
            if reply["id"] != id {
                continue;
            }
            return match reply.get("error") {
                Some(error) => Err(format!("{method}: {error}")),
                None => Ok(reply["result"].clone()),
            };
        }
    }

    fn send(&mut self, message: &Value) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(message).expect("JSON serializes");
        let len = u32::try_from(bytes.len()).map_err(std::io::Error::other)?;
        self.stream.write_all(&len.to_be_bytes())?;
        self.stream.write_all(&bytes)
    }

    fn receive(&mut self) -> std::io::Result<Value> {
        let mut header = [0; 4];
        self.stream.read_exact(&mut header)?;
        let mut message = vec![0; u32::from_be_bytes(header) as usize];
        self.stream.read_exact(&mut message)?;
        serde_json::from_slice(&message).map_err(std::io::Error::other)
    }
}
