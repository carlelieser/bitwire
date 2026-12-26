//! The `engine` command: `status`, `start`, `stop`, and `restart`.
#![cfg(unix)]

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bw_core::api::{Request, Response};
use bw_core::paths;
use serde_json::{Value, json};

use crate::support::changing::jobs;
use crate::support::fake::{serve, welcome};
use crate::support::launcher::{InProcess, run_args, start_now};
use crate::support::library::Held;
use crate::support::schema::violations_of_result;
use crate::support::{Unreachable, run_with};

fn held() -> Held {
    Held::start(jobs(), 100)
}

/// Mirrors the status block's padding, so the expected lines are exact.
fn row(label: &str, value: &str) -> String {
    format!("{label:<8}{value}")
}

#[tokio::test]
async fn status_prints_version_uptime_data_and_clients() {
    let held = held();
    let data = held.data_dir().to_string_lossy().to_string();

    let ran = held.bitwire(&["engine", "status"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.out,
        format!(
            "{}\n{}\n{}\n{}\n",
            row("Version", "9.9.9"),
            row("Uptime", "3m 12s"),
            row("Data", &data),
            row("Clients", "2"),
        )
    );
}

#[tokio::test]
async fn status_json_prints_the_engine_status() {
    let held = held();

    let ran = held.bitwire(&["engine", "status", "--json"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(
        violations_of_result("engine.status", &document),
        Vec::<String>::new()
    );
    assert_eq!(document["version"], "9.9.9");
    assert_eq!(document["uptimeSeconds"], 192);
    assert_eq!(document["clients"], 2);
}

#[tokio::test]
async fn status_without_an_engine_says_it_is_not_running() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");

    let ran = run_with(
        &["engine", "status", "--data-dir", data.to_str().expect("UTF-8")],
        |_| Unreachable,
    )
    .await;

    assert_eq!((ran.code, ran.out.as_str()), (3, ""));
    assert_eq!(ran.err, "error: Bitwire engine isn't running.\n");
}

#[tokio::test]
async fn stop_shuts_the_engine_down() {
    let held = held();

    let ran = held.bitwire(&["engine", "stop"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Stopped.\n"));
    assert_eq!(held.seen.params_of("engine.shutdown").len(), 1);
}

#[tokio::test]
async fn start_launches_the_engine() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let launcher = InProcess::default();

    let ran = run_args(&["engine", "start"], &data, start_now(launcher.clone(), 3)).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Started.\n"), "{}", ran.err);
    assert_eq!(launcher.started(), 1);
    launcher.stop().await;
}

#[tokio::test]
async fn restart_stops_the_running_engine_and_starts_a_fresh_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    // The fake engine records the shutdown and removes its endpoint record, as
    // a clean stop does, so the fresh start does not meet the folder held.
    let is_shut_down = Arc::new(AtomicBool::new(false));
    let recorded = Arc::clone(&is_shut_down);
    let answer = Arc::new(
        move |request: &Request, data_dir: &Path| match request.method.as_str() {
            "api.hello" => Some(welcome(request)),
            "engine.shutdown" => {
                recorded.store(true, Ordering::SeqCst);
                std::fs::remove_file(paths::endpoint_record(data_dir)).ok();
                Some(Response::success(request.id.clone(), json!({})))
            }
            _ => None,
        },
    );
    serve(&data, "t", answer);
    let launcher = InProcess::default();

    let ran = run_args(&["engine", "restart"], &data, start_now(launcher.clone(), 3)).await;

    assert_eq!((ran.code, ran.out.as_str()), (0, "Restarted.\n"), "{}", ran.err);
    assert!(
        is_shut_down.load(Ordering::SeqCst),
        "the running engine was stopped"
    );
    assert_eq!(launcher.started(), 1, "a fresh engine was started");
    launcher.stop().await;
}
