//! `bitwire` run against a fake engine whose settings answers a test
//! writes: an engine of an earlier build, or one whose reply is not this
//! build's `SettingsView`.

use std::path::Path;
use std::sync::Arc;

use bw_core::api::{ErrorKind, Request, Response, RpcError};
use serde_json::Value;

use super::fake::{serve, welcome};
use super::{Ran, Running, Setup, run_with};

/// The key an engine of an earlier build lacks.
pub const ADDED_SINCE: &str = "welcome.version";

/// This build's settings, as an engine from before `welcome.version` sends them.
pub async fn earlier_settings() -> Value {
    let mut view = this_build_settings().await;
    let values = view.as_object_mut().expect("an object");
    values.remove(ADDED_SINCE);
    values["sources"]
        .as_object_mut()
        .expect("the sources")
        .remove(ADDED_SINCE);
    view
}

/// This build's settings, as a real engine sends them.
pub async fn this_build_settings() -> Value {
    let server = Running::start(Setup::default()).await;
    let view = server.settings_get().await;
    server.stop().await;
    view
}

/// Answers every call with `settings`.
pub fn answering(settings: Value) -> Arc<dyn Fn(&Request) -> Response + Send + Sync> {
    Arc::new(move |request| Response::success(request.id.clone(), settings.clone()))
}

/// A refusal of `request` of `kind`, saying `reason`.
pub fn refusal(request: &Request, kind: ErrorKind, reason: &str) -> Response {
    Response::failure(request.id.clone(), RpcError::new(kind, reason))
}

/// Runs `bitwire args` against a fake that welcomes the hello and answers
/// every other call with `answer`.
pub async fn run_against(answer: Arc<dyn Fn(&Request) -> Response + Send + Sync>, args: &[&str]) -> Ran {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let answered = Arc::new(move |request: &Request, _: &Path| {
        Some(match request.method.as_str() {
            "api.hello" => welcome(request),
            _ => answer(request),
        })
    });
    serve(&data, "t", answered);
    let data = data.to_str().expect("UTF-8");
    let args: Vec<&str> = args
        .iter()
        .copied()
        .chain(["--no-spawn", "--data-dir", data])
        .collect();
    run_with(&args, bitwire::LocalEngine::new).await
}
