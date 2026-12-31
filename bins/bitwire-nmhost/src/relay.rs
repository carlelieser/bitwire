//! The port loop: frames in, replies out, and the engine connection held
//! while the port is open and closed when it closes. stdout carries frames
//! only; every line goes to the host's log.

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::api::ErrorKind;
use bw_rpc_client::ClientError;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

use crate::caller::Caller;
use crate::capture;
use crate::codec::{self, WriteError};
use crate::engine::{Engine, Link};
use crate::log::{self, Log};
use crate::open::{self, Launch};
use crate::protocol::{Body, HostError, OpenRoute, PROTOCOL_VERSION, Request, reply};

/// What ends the run: the port closed, or a frame the host could not read.
pub enum Exit {
    Closed,
    Protocol,
}

pub struct Host {
    data_dir: Option<PathBuf>,
    launch: Launch,
    link: Link,
    log: Log,
}

impl Host {
    pub fn new(caller: Caller, data_dir: Option<PathBuf>, engine: Arc<dyn Engine>, launch: Launch) -> Self {
        let log = log::open(data_dir.as_deref());
        let link = Link::new(engine, caller);
        Self {
            data_dir,
            launch,
            link,
            log,
        }
    }

    pub async fn answer(&mut self, request: &Request) -> Result<Value, HostError> {
        match &request.body {
            Body::Hello { .. } => self.hello().await,
            Body::Capture(body) => self.engine_call("job.add", capture::add_params(body)?).await,
            Body::Probe(body) => self.engine_call("job.probe", capture::probe_params(body)?).await,
            Body::ListRecent { limit } => {
                self.engine_call("capture.listRecent", json!({ "limit": limit }))
                    .await
            }
            Body::GetSettings => self.engine_call("capture.getSettings", json!({})).await,
            Body::SetSiteRule { site, rule } => {
                self.engine_call(
                    "capture.setSiteRule",
                    json!({ "site": site, "rule": rule.as_str() }),
                )
                .await
            }
            Body::Open { route, links } => self.open(route, links.as_ref()),
        }
    }

    async fn hello(&mut self) -> Result<Value, HostError> {
        let engine = self.engine_version().await?;
        Ok(json!({
            "protocol": PROTOCOL_VERSION,
            "app": env!("CARGO_PKG_VERSION"),
            "engine": engine,
        }))
    }

    async fn engine_version(&mut self) -> Result<String, HostError> {
        let data_dir = self.data_dir.as_deref().ok_or(no_folder())?;
        let version = self.link.engine_version(data_dir).await.map_err(engine_refused)?;
        Ok(version.to_owned())
    }

    async fn engine_call(&mut self, method: &str, params: Value) -> Result<Value, HostError> {
        let result = self
            .link
            .request(self.data_dir.as_deref().ok_or(no_folder())?, method, &params)
            .await
            .map_err(engine_refused);
        self.log_outcome(method, &result);
        result
    }

    fn log_outcome(&mut self, method: &str, result: &Result<Value, HostError>) {
        match result {
            Ok(value) if method == "job.add" => self.note_added(value),
            Ok(_) => {}
            Err(error) => self
                .log
                .note(&format!("the call to {method} failed: {}", error.summary())),
        }
    }

    fn note_added(&mut self, result: &Value) {
        let Some(ids) = result.get("ids").and_then(Value::as_array) else {
            return;
        };
        for id in ids.iter().filter_map(Value::as_str) {
            self.log.note(&format!("added the job {id}"));
        }
    }

    fn open(&mut self, route: &OpenRoute, links: Option<&Vec<String>>) -> Result<Value, HostError> {
        let route = open::open(route, links, self.data_dir.as_deref(), &self.launch)?;
        self.log.note(&format!("opened {route}"));
        Ok(json!(route))
    }
}

fn no_folder() -> HostError {
    HostError::Unreachable("the host has no data folder, so no engine".to_owned())
}

fn engine_refused(error: ClientError) -> HostError {
    match error {
        ClientError::Rpc(rpc) => HostError::Engine {
            kind: rpc.kind().unwrap_or(ErrorKind::Internal).name().to_owned(),
            message: rpc.message,
            data: rpc.data,
        },
        ClientError::Io(_) | ClientError::NotSent(_) => {
            HostError::Unreachable("no engine answered; start Bitwire and try again".to_owned())
        }
        ClientError::TooLarge { len } => HostError::Invalid(format!(
            "the call would be {len} bytes, more than one message holds"
        )),
        ClientError::Protocol(message) => HostError::Engine {
            kind: ErrorKind::Internal.name().to_owned(),
            message,
            data: Value::Null,
        },
        ClientError::Timeout { .. } => {
            HostError::Unreachable("no engine answered; start Bitwire and try again".to_owned())
        }
    }
}

pub async fn serve<R: AsyncRead + Unpin, W: AsyncWrite + Unpin>(
    input: &mut R,
    output: &mut W,
    host: &mut Host,
) -> Exit {
    loop {
        let request = match codec::read(input).await {
            Ok(Some(request)) => request,
            Ok(None) => {
                host.log.note("the port closed");
                return Exit::Closed;
            }
            Err(error) => {
                host.log.note(&format!("the frame could not be read: {error}"));
                return Exit::Protocol;
            }
        };
        let outcome = host.answer(&request).await;
        if send(output, &mut host.log, request.id, outcome).await {
            return Exit::Closed;
        }
    }
}

/// Writes the reply, replacing one past the browser's limit with a refusal;
/// `true` once the port is gone.
async fn send<W: AsyncWrite + Unpin>(
    output: &mut W,
    log: &mut Log,
    id: u64,
    outcome: Result<Value, HostError>,
) -> bool {
    let frame = reply(id, outcome);
    match codec::write(output, &frame).await {
        Ok(()) => false,
        Err(WriteError::TooLarge(len)) => {
            let reason = format!("a reply of {len} bytes is more than the 1 MB limit");
            log.note(&reason);
            codec::write(output, &reply(id, Err(HostError::Invalid(reason))))
                .await
                .is_err()
        }
        Err(WriteError::Io(_)) => true,
    }
}
