//! Replies of an engine from an earlier build, which lack the fields added
//! since: `bitwire` reads them as it reads this build's (ARCHITECTURE,
//! Updates: clients of a different version keep working). Each reply
//! holds only the fields the oldest engine whose replies the CLI decodes
//! sends (#488).

use std::path::Path;
use std::sync::Arc;

use bw_core::api::{Request, Response};
use serde_json::{Value, json};

use crate::support::fake::serve;
use crate::support::{Ran, run_with};

const QUEUE: &str = "01H00000000000000000000001";

/// A hello that names no `methods`, as an engine from before they were listed answers.
fn earlier_hello() -> Value {
    json!({ "version": 1, "engine": "0.0.1", "scope": "admin" })
}

/// A job as the oldest engine sends it: the required fields only.
fn earlier_job() -> Value {
    json!({
        "id": "01H1000000000000000000000A",
        "queue": QUEUE,
        "name": "a.iso",
        "input": "https://example.com/a.iso",
        "state": "queued",
        "category": "other",
        "isCategoryChosen": false,
        "completedBytes": 0,
        "createdAt": 1,
        "conflict": "rename",
    })
}

fn earlier_queue() -> Value {
    json!({ "id": QUEUE, "name": "Main", "maxActive": 3, "isPaused": false, "isDefault": true })
}

/// Runs `bitwire args` against a fake whose hello is `hello` and whose
/// other calls `answer` answers.
async fn against(hello: Value, answer: fn(&str) -> Value, args: &[&str]) -> Ran {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let answered = Arc::new(move |request: &Request, _: &Path| {
        let result = match request.method.as_str() {
            "api.hello" => hello.clone(),
            method => answer(method),
        };
        Some(Response::success(request.id.clone(), result))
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

fn earlier_answer(method: &str) -> Value {
    match method {
        "job.list" => json!({ "jobs": [earlier_job()] }),
        "queue.list" => json!({ "queues": [earlier_queue()] }),
        "settings.get" => json!({}),
        other => panic!("unexpected {other}"),
    }
}

#[tokio::test]
async fn a_hello_without_methods_is_read() {
    let ran = against(earlier_hello(), earlier_answer, &["ls"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    assert!(ran.out.contains("a.iso"), "{}", ran.out);
}

#[tokio::test]
async fn a_job_with_only_its_required_fields_is_listed() {
    let hello = json!({ "version": 1, "engine": "0.0.1", "scope": "admin", "methods": [] });
    let ran = against(hello, earlier_answer, &["ls"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    assert!(ran.out.contains("a.iso"), "{}", ran.out);
}

#[tokio::test]
async fn a_queue_with_only_its_required_fields_is_listed() {
    let hello = json!({ "version": 1, "engine": "0.0.1", "scope": "admin", "methods": [] });
    let ran = against(hello, earlier_answer, &["limit"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    assert!(ran.out.contains("queue Main"), "{}", ran.out);
}
