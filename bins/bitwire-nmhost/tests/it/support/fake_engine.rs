//! The fake engine: answers over in-memory pipes, records what it was asked,
//! and answers `api.hello` with the `capture` scope as the real one does.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

use bitwire_nmhost::engine;
use bw_core::api::{ErrorKind, Request as RpcRequest, Response, RpcError, frame_header, frame_len};
use bw_rpc_client::Client;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::support::ENGINE_VERSION;

#[derive(Clone)]
pub enum Answer {
    Result(Value),
    Error(RpcError),
}

#[derive(Default)]
struct State {
    answers: HashMap<String, Answer>,
    seen: Vec<(String, Value)>,
}

pub struct FakeEngine {
    state: Arc<Mutex<State>>,
    connects: Arc<Mutex<usize>>,
}

impl FakeEngine {
    pub fn new() -> Self {
        let hello = json!({
            "version": 1,
            "engine": ENGINE_VERSION,
            "scope": "capture",
            "methods": [],
        });
        let mut state = State::default();
        state
            .answers
            .insert("api.hello".to_owned(), Answer::Result(hello));
        Self {
            state: Arc::new(Mutex::new(state)),
            connects: Arc::new(Mutex::new(0)),
        }
    }

    /// The answer every later call to `method` gets.
    pub fn answer(&self, method: &str, answer: Answer) {
        self.state
            .lock()
            .expect("state lock")
            .answers
            .insert(method.to_owned(), answer);
    }

    pub fn result(&self, method: &str, result: Value) {
        self.answer(method, Answer::Result(result));
    }

    pub fn refuse(&self, method: &str, kind: ErrorKind, message: &str) {
        self.answer(method, Answer::Error(RpcError::new(kind, message)));
    }

    /// The params of every call to `method`, in order.
    pub fn seen(&self, method: &str) -> Vec<Value> {
        self.state
            .lock()
            .expect("state lock")
            .seen
            .iter()
            .filter(|(name, _)| name == method)
            .map(|(_, params)| params.clone())
            .collect()
    }

    pub fn connections(&self) -> usize {
        *self.connects.lock().expect("connects lock")
    }
}

impl engine::Engine for FakeEngine {
    fn connect<'a>(
        &self,
        _data_dir: &'a Path,
    ) -> Pin<Box<dyn Future<Output = io::Result<Client>> + Send + 'a>> {
        let state = Arc::clone(&self.state);
        let connects = Arc::clone(&self.connects);
        Box::pin(async move {
            *connects.lock().expect("connects lock") += 1;
            let (host_end, engine_end) = tokio::io::duplex(64 * 1024);
            tokio::spawn(answer(state, engine_end));
            Ok(Client::over(host_end))
        })
    }
}

async fn answer(state: Arc<Mutex<State>>, mut engine_end: DuplexStream) {
    while let Some(request) = read(&mut engine_end).await {
        let response = {
            let mut state = state.lock().expect("state lock");
            state.seen.push((request.method.clone(), request.params.clone()));
            respond(&request, &state.answers)
        };
        write(&mut engine_end, &response).await;
    }
}

fn respond(request: &RpcRequest, answers: &HashMap<String, Answer>) -> Response {
    let answer = answers.get(&request.method);
    match answer {
        Some(Answer::Result(result)) => Response::success(request.id.clone(), result.clone()),
        Some(Answer::Error(error)) => Response::failure(request.id.clone(), error.clone()),
        None => Response::success(request.id.clone(), Value::Null),
    }
}

async fn read(engine_end: &mut DuplexStream) -> Option<RpcRequest> {
    let mut header = [0; 4];
    engine_end.read_exact(&mut header).await.ok()?;
    let len = frame_len(header).ok()?;
    let mut body = vec![0; len];
    engine_end.read_exact(&mut body).await.ok()?;
    serde_json::from_slice(&body).ok()
}

async fn write(engine_end: &mut DuplexStream, response: &Response) {
    let body = serde_json::to_vec(response).expect("a response");
    let header = frame_header(body.len()).expect("a header");
    engine_end.write_all(&header).await.expect("write");
    engine_end.write_all(&body).await.expect("write");
}
