use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bw_core::api::events::{EVENT_KINDS, SubscribeParams, SubscribeResult, UnsubscribeParams};
use bw_core::api::{
    ErrorKind, HelloParams, HelloResult, Id, Request, Response, RpcError, Scope, select_version,
};
use serde_json::Value;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use crate::feed::Feed;
use crate::{
    Outcome, ServerConfig, add, catalog, commands, counts, diagnostics, duplicates, folders, fs,
    jobs, list, parse, plugins, queues, reply, settings,
};

mod apart;
mod probes;
#[cfg(test)]
mod scope_tests;

use apart::{APART, Apart};
use probes::{PROBE, Probes};

/// One connection's state: unauthenticated until `api.hello` succeeds.
pub struct Session {
    config: Arc<ServerConfig>,
    scope: Option<Scope>,
    outbound: mpsc::Sender<Vec<u8>>,
    subscriptions: HashMap<u64, JoinHandle<()>>,
    next_subscription: u64,
    apart: Apart,
    probes: Probes,
}

impl Session {
    pub fn new(config: Arc<ServerConfig>, outbound: mpsc::Sender<Vec<u8>>) -> Self {
        Self {
            apart: Apart::new(Arc::clone(&config), outbound.clone()),
            probes: Probes::new(Arc::clone(&config), outbound.clone()),
            config,
            scope: None,
            outbound,
            subscriptions: HashMap::new(),
            next_subscription: 0,
        }
    }

    /// Whether `api.hello` has succeeded on this connection.
    pub fn is_authenticated(&self) -> bool {
        self.scope.is_some()
    }

    pub fn bounds(&self) -> &crate::Bounds {
        &self.config.bounds
    }

    /// Set once the engine is asked to stop.
    pub fn shutdown(&self) -> watch::Receiver<bool> {
        self.config.shutdown.subscribe()
    }

    /// The response to one message; `None` for notifications.
    pub async fn handle(&mut self, message: &[u8]) -> Option<Response> {
        let request: Request = match serde_json::from_slice(message) {
            Ok(request) => request,
            Err(error) => {
                return Some(Response::failure(
                    None,
                    RpcError::new(ErrorKind::ParseError, error.to_string()),
                ));
            }
        };
        if self.is_apart(&request) && request.method == PROBE {
            self.probes.answer(request).await;
            return None;
        }
        if self.is_apart(&request) {
            return self.apart.answer(request);
        }
        let outcome = self.dispatch(&request).await;
        Some(respond(request.id?, outcome))
    }

    /// Whether `request` is a call, allowed on this connection, to a method
    /// answered apart; anything else is refused or answered in turn.
    fn is_apart(&self, request: &Request) -> bool {
        let is_call = request.id.is_some() && request.jsonrpc == "2.0";
        let is_apart = |name: &str| APART.contains(&name) || name == PROBE;
        let method = catalog::find(&request.method).filter(|method| is_apart(method.name));
        let is_allowed = self
            .scope
            .zip(method)
            .is_some_and(|(scope, method)| catalog::allows(scope, method));
        is_call && is_allowed
    }

    async fn dispatch(&mut self, request: &Request) -> Outcome {
        if request.jsonrpc != "2.0" {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "jsonrpc must be \"2.0\"",
            ));
        }
        let Some(scope) = self.scope else {
            if request.method == "api.hello" {
                return self.hello(request.id.as_ref(), &request.params);
            }
            return Err(RpcError::new(
                ErrorKind::Unauthorized,
                "the first call must be api.hello",
            ));
        };
        if request.method == "api.hello" {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello was already called",
            ));
        }
        let method = catalog::find(&request.method).ok_or_else(|| {
            RpcError::new(
                ErrorKind::MethodNotFound,
                format!("unknown method {}", request.method),
            )
        })?;
        if !catalog::allows(scope, method) {
            return Err(RpcError::new(
                ErrorKind::Forbidden,
                format!("{} needs more than {scope:?}", method.name),
            ));
        }
        folders::check(&self.config.engine, scope, method.name, &request.params)?;
        self.call(method.name, request.params.clone()).await
    }

    /// How much a result lists.
    fn listing(&self) -> bw_core::api::listing::Listing {
        self.config.bounds.listing
    }

    async fn call(&mut self, method: &str, params: Value) -> Outcome {
        let engine = &self.config.engine;
        match method {
            "engine.status" => jobs::status(engine, &self.config.engine_version).await,
            "engine.pauseAll" => commands::pause_all(engine, self.listing()).await,
            "engine.resumeAll" => commands::resume_all(engine, self.listing()).await,
            "engine.setLimits" => settings::set_limits(engine, params).await,
            "engine.diagnostics" => diagnostics::report(&self.config).await,
            "engine.shutdown" => {
                self.config.shutdown.send_replace(true);
                Ok(Value::Null)
            }
            "job.get" => commands::get(engine, params).await,
            "job.list" => list::list(engine, params, self.config.bounds.listing).await,
            "job.counts" => counts::counts(engine).await,
            "job.checkDuplicates" => duplicates::check(engine, params).await,
            "job.probe" => jobs::probe(engine, params).await,
            "job.add" => add::add(engine, params, &self.config.bounds).await,
            "job.pause" => jobs::pause(engine, params, self.listing()).await,
            "job.resume" => jobs::resume(engine, params, self.listing()).await,
            "job.remove" => jobs::remove(engine, params, self.listing()).await,
            "job.restore" => jobs::restore(engine, params, self.listing()).await,
            "job.update" => commands::update(engine, params).await,
            "job.retry" => commands::retry(engine, params, self.listing()).await,
            "job.refreshSource" => commands::refresh_source(engine, params).await,
            "job.forget" => commands::forget(engine, params, self.listing()).await,
            "job.move" => queues::move_jobs(engine, params, self.listing()).await,
            "fs.freeSpace" => fs::free_space(engine, params).await,
            queue if queue.starts_with("queue.") => queues::call(engine, queue, params).await,
            plugin if plugin.starts_with("plugin.") => plugins::call(engine, plugin, params).await,
            setting if setting.starts_with("settings.") => settings::call(engine, setting, params).await,
            "history.countExpired" => settings::count_expired(engine, params).await,
            proxy if proxy.starts_with("proxy.") => settings::proxy(engine, proxy, params).await,
            "events.subscribe" => self.subscribe(params),
            "events.unsubscribe" => self.unsubscribe(params),
            _ => Err(RpcError::new(
                ErrorKind::Internal,
                format!("{method} has no handler"),
            )),
        }
    }

    fn subscribe(&mut self, params: Value) -> Outcome {
        let params: SubscribeParams = parse(params)?;
        let kinds = params.kinds.map(HashSet::from_iter);
        let unknown = kinds
            .iter()
            .flatten()
            .find(|kind: &&String| !EVENT_KINDS.contains(&kind.as_str()));
        if let Some(kind) = unknown {
            return Err(RpcError::new(
                ErrorKind::InvalidParams,
                format!("unknown event {kind}"),
            ));
        }
        let feed = Feed {
            engine: self.config.engine.clone(),
            kinds,
            outbound: self.outbound.clone(),
            max_message_bytes: self.config.bounds.max_message_bytes,
        };
        self.next_subscription += 1;
        let task = tokio::spawn(feed.run((self.config.events)()));
        self.subscriptions.insert(self.next_subscription, task);
        reply(&SubscribeResult {
            subscription: self.next_subscription,
        })
    }

    fn unsubscribe(&mut self, params: Value) -> Outcome {
        let params: UnsubscribeParams = parse(params)?;
        let task = self
            .subscriptions
            .remove(&params.subscription)
            .ok_or_else(|| RpcError::new(ErrorKind::NotFound, "no such subscription"))?;
        task.abort();
        Ok(Value::Null)
    }

    fn hello(&mut self, id: Option<&Id>, params: &Value) -> Outcome {
        if id.is_none() {
            return Err(RpcError::new(
                ErrorKind::InvalidRequest,
                "api.hello must be a call, not a notification",
            ));
        }
        let params: HelloParams = parse(params.clone())?;
        if !same_secret(params.token.as_bytes(), self.config.token.as_bytes()) {
            return Err(RpcError::new(ErrorKind::Unauthorized, "invalid token"));
        }
        let version = select_version(&params.versions)
            .ok_or_else(|| RpcError::new(ErrorKind::VersionUnsupported, "no common API version"))?;
        let scope = Scope::Admin;
        self.scope = Some(scope);
        reply(&HelloResult {
            version,
            engine: self.config.engine_version.clone(),
            scope,
            methods: catalog::served(scope),
        })
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for task in self.subscriptions.values() {
            task.abort();
        }
    }
}

fn respond(id: Id, outcome: Outcome) -> Response {
    match outcome {
        Ok(result) => Response::success(Some(id), result),
        Err(error) => Response::failure(Some(id), error),
    }
}

/// Compares without stopping at the first difference, so timing does not
/// reveal how much of a guessed token was right.
fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    let differences = given.iter().zip(expected).fold(0, |acc, (a, b)| acc | (a ^ b));
    given.len() == expected.len() && differences == 0
}
