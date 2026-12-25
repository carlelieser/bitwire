//! `bitwire config` against an engine of an earlier build, whose settings
//! lack a key added since (ARCHITECTURE §15, Updates: clients of a
//! different version keep working).

use std::path::Path;
use std::sync::Arc;

use bw_core::api::{Request, Response};
use serde_json::Value;

use crate::support::fake::{serve, welcome};
use crate::support::{Ran, Running, Setup, pairs, run_with};

const ADDED_SINCE: &str = "welcome.version";

/// This build's settings, as an engine from before `welcome.version` sends them.
async fn earlier_settings() -> Value {
    let server = Running::start(Setup::default()).await;
    let mut view = server.settings_get().await;
    server.stop().await;
    let values = view.as_object_mut().expect("an object");
    values.remove(ADDED_SINCE);
    values["sources"]
        .as_object_mut()
        .expect("the sources")
        .remove(ADDED_SINCE);
    view
}

/// Runs `bitwire args` against a fake that answers `settings.get` with
/// the earlier engine's settings.
async fn against_earlier(args: &[&str]) -> Ran {
    against(earlier_settings().await, args).await
}

async fn against(settings: Value, args: &[&str]) -> Ran {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let answer = Arc::new(move |request: &Request, _: &Path| {
        Some(match request.method.as_str() {
            "api.hello" => welcome(request),
            _ => Response::success(request.id.clone(), settings.clone()),
        })
    });
    serve(&data, "t", answer);
    let data = data.to_str().expect("UTF-8");
    let args: Vec<&str> = args
        .iter()
        .copied()
        .chain(["--no-spawn", "--data-dir", data])
        .collect();
    run_with(&args, bitwire::LocalEngine::new).await
}

#[tokio::test]
async fn get_reads_a_setting_the_earlier_engine_has() {
    let ran = against_earlier(&["config", "get", "connections.per_job"]).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "8\n", ""));
}

#[tokio::test]
async fn show_prints_the_settings_the_earlier_engine_has() {
    let ran = against_earlier(&["config", "show"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let shown = pairs(&ran.out);
    assert_eq!(shown["connections.per_job"], "8");
    assert!(!shown.contains_key(ADDED_SINCE), "{}", ran.out);
}

#[tokio::test]
async fn json_is_the_earlier_engine_s_answer_as_it_sent_it() {
    let settings = earlier_settings().await;

    let ran = against(settings.clone(), &["config", "show", "--json"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("one JSON document");
    assert_eq!(document, settings);
}

#[tokio::test]
async fn get_of_the_key_the_earlier_engine_lacks_says_so() {
    let ran = against_earlier(&["config", "get", ADDED_SINCE]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(ran.err, "error: the engine's settings have no welcome.version\n");
}
