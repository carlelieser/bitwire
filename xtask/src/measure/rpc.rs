//! Spoken by hand, since xtask depends on no workspace crate (ARCHITECTURE §9).

use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// The longest message either side sends (ARCHITECTURE §9.2).
const MAX_MESSAGE: usize = 16 * 1024 * 1024;

pub const CALL_TIMEOUT: Duration = Duration::from_secs(30);

pub struct Rpc {
    stream: UnixStream,
    last_id: u64,
    timeout: Duration,
    pub engine: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub state: String,
    pub completed_bytes: u64,
    pub error_kind: Option<String>,
}

impl Rpc {
    /// The timeouts are set here, while the other end is there to take them:
    /// some systems refuse them after it has closed.
    pub fn over(stream: UnixStream, timeout: Duration) -> io::Result<Self> {
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        Ok(Self {
            stream,
            last_id: 0,
            timeout,
            engine: String::new(),
        })
    }

    pub fn connect(socket: &Path, token: &str) -> Result<Self, String> {
        let stream = UnixStream::connect(socket)
            .map_err(|error| format!("connect to {}: {error}", socket.display()))?;
        let mut rpc = Self::over(stream, CALL_TIMEOUT)
            .map_err(|error| format!("set the timeouts of {}: {error}", socket.display()))?;
        let client = json!({ "name": "xtask-bench", "version": env!("CARGO_PKG_VERSION") });
        let hello = rpc.call(
            "api.hello",
            json!({ "client": client, "token": token, "versions": [1] }),
        )?;
        rpc.engine = hello["engine"]
            .as_str()
            .ok_or_else(|| format!("api.hello named no engine version: {hello}"))?
            .to_owned();
        Ok(rpc)
    }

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
        let error_kind = job["error"]["kind"].as_str().map(str::to_owned);
        state
            .zip(completed_bytes)
            .map(|(state, completed_bytes)| Job {
                state,
                completed_bytes,
                error_kind,
            })
            .ok_or_else(|| format!("job.get {id}: no state or completedBytes in {job}"))
    }

    /// Skips any notification sent before the result. An error reply fails it,
    /// whether it names this call or has no id.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.last_id += 1;
        let id = self.last_id;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let failed = |error: io::Error| format!("{method}: {error}");
        let deadline = Instant::now() + self.timeout;
        self.send(&request).map_err(failed)?;
        loop {
            let reply = self.receive(deadline).map_err(failed)?;
            let is_ours = reply["id"] == id;
            match reply.get("error") {
                Some(error) if is_ours || reply["id"].is_null() => {
                    return Err(format!("{method}: {}", describe(error)));
                }
                None if is_ours => return Ok(reply["result"].clone()),
                _ => {}
            }
        }
    }

    fn send(&mut self, message: &Value) -> io::Result<()> {
        let bytes = serde_json::to_vec(message).expect("JSON serializes");
        let len = u32::try_from(bytes.len()).map_err(io::Error::other)?;
        self.stream.write_all(&len.to_be_bytes())?;
        self.stream.write_all(&bytes)
    }

    fn receive(&mut self, deadline: Instant) -> io::Result<Value> {
        let mut header = [0; 4];
        self.read_by(deadline, &mut header)?;
        let len = u32::from_be_bytes(header) as usize;
        if len > MAX_MESSAGE {
            return Err(io::Error::new(
                ErrorKind::InvalidData,
                format!("a message of {len} bytes exceeds the 16 MiB limit"),
            ));
        }
        let mut message = vec![0; len];
        self.read_by(deadline, &mut message)?;
        serde_json::from_slice(&message).map_err(io::Error::other)
    }

    /// Fills `buffer`, unless `deadline` has passed or a read waits as long
    /// as the connection's timeout.
    fn read_by(&mut self, deadline: Instant, buffer: &mut [u8]) -> io::Result<()> {
        let timed_out = || io::Error::new(ErrorKind::TimedOut, "timed out waiting for the engine");
        if Instant::now() >= deadline {
            return Err(timed_out());
        }
        self.stream
            .read_exact(buffer)
            .map_err(|error| match error.kind() {
                ErrorKind::WouldBlock | ErrorKind::TimedOut => timed_out(),
                _ => error,
            })
    }
}

fn describe(error: &Value) -> String {
    match (error["code"].as_i64(), error["message"].as_str()) {
        (Some(code), Some(message)) => format!("error {code}: {message}"),
        _ => error.to_string(),
    }
}
