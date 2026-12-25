//! What a command exits with when the engine refuses a call, its hello, or
//! does not answer (ARCHITECTURE §10.2): one mapping from the error's typed
//! kind, whatever the command.

use std::path::Path;
use std::sync::Arc;

use bw_core::api::{ErrorKind, Request, Response, RpcError};
use serde_json::{Value, json};

use crate::support::changing::jobs;
use crate::support::fake::{serve, serve_dropping, welcome};
use crate::support::library::{Held, Override};
use crate::support::run_with;

/// Runs `limit 5M` against a fake that answers the call with `reply`;
/// `None` is no answer.
async fn limit_when(reply: Option<RpcError>) -> crate::support::Ran {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let answer = Arc::new(move |request: &Request, _: &Path| {
        if request.method == "api.hello" {
            return Some(welcome(request));
        }
        let error = reply.clone()?;
        Some(Response::failure(request.id.clone(), error))
    });
    serve(&data, "t", answer);
    let data = data.to_str().expect("UTF-8");
    run_with(
        &["limit", "5M", "--no-spawn", "--data-dir", data],
        bitwire::LocalEngine::new,
    )
    .await
}

#[tokio::test]
async fn a_refused_value_or_unknown_reference_exits_2() {
    for kind in [
        ErrorKind::InvalidParams,
        ErrorKind::InvalidInput,
        ErrorKind::NotFound,
        ErrorKind::UnsupportedLocator,
    ] {
        let ran = limit_when(Some(RpcError::new(kind, "the engine's reason"))).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{kind:?}");
        assert_eq!(ran.err, "error: the engine's reason\n", "{kind:?}");
    }
}

#[tokio::test]
async fn any_other_typed_error_exits_1() {
    for kind in [
        ErrorKind::Internal,
        ErrorKind::Storage,
        ErrorKind::Busy,
        ErrorKind::InvalidState,
    ] {
        let ran = limit_when(Some(RpcError::new(kind, "the engine's reason"))).await;

        assert_eq!((ran.code, ran.out.as_str()), (1, ""), "{kind:?}");
        assert_eq!(ran.err, "error: the engine's reason\n", "{kind:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_call_the_engine_does_not_answer_exits_3_at_its_deadline() {
    let ran = limit_when(None).await;

    assert_eq!((ran.code, ran.out.as_str()), (3, ""));
    assert_eq!(ran.err, "error: engine.setLimits got no answer within 30 s\n");
}

/// Runs `limit 5M` against a fake that answers the hello with `hello`.
async fn limit_after_hello(hello: fn(&Request) -> Response) -> crate::support::Ran {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let answer = Arc::new(move |request: &Request, _: &Path| {
        assert_eq!(request.method, "api.hello", "a call after a failed hello");
        Some(hello(request))
    });
    serve(&data, "t", answer);
    let data = data.to_str().expect("UTF-8");
    run_with(
        &["limit", "5M", "--no-spawn", "--data-dir", data],
        bitwire::LocalEngine::new,
    )
    .await
}

#[tokio::test]
async fn a_hello_the_engine_refuses_exits_3_whatever_its_kind() {
    let refusals: [fn(&Request) -> Response; 3] = [
        |request| refused(request, ErrorKind::VersionUnsupported),
        |request| refused(request, ErrorKind::InvalidParams),
        |request| refused(request, ErrorKind::Internal),
    ];

    for refusal in refusals {
        let ran = limit_after_hello(refusal).await;

        assert_eq!((ran.code, ran.out.as_str()), (3, ""), "{}", ran.err);
        assert_eq!(ran.err, "error: the engine's reason\n");
    }
}

fn refused(request: &Request, kind: ErrorKind) -> Response {
    Response::failure(request.id.clone(), RpcError::new(kind, "the engine's reason"))
}

#[tokio::test]
async fn a_hello_answered_with_no_hello_exits_3() {
    let ran =
        limit_after_hello(|request| Response::success(request.id.clone(), json!({ "no": "hello" }))).await;

    assert_eq!((ran.code, ran.out.as_str()), (3, ""), "{}", ran.err);
    assert!(
        ran.err.starts_with("error: bad reply from engine: "),
        "{}",
        ran.err
    );
}

#[tokio::test]
async fn a_connection_lost_mid_call_exits_3() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    serve_dropping(&data);
    let data = data.to_str().expect("UTF-8");

    let ran = run_with(
        &["limit", "5M", "--no-spawn", "--data-dir", data],
        bitwire::LocalEngine::new,
    )
    .await;

    assert_eq!((ran.code, ran.out.as_str()), (3, ""), "{}", ran.err);
    assert!(
        ran.err
            .starts_with("error: the connection to the engine failed: "),
        "{}",
        ran.err
    );
}

#[tokio::test]
async fn a_refusal_is_told_by_its_code_whatever_its_data() {
    for data in [Value::Null, json!("not error data")] {
        let error = RpcError {
            code: ErrorKind::InvalidParams.code(),
            message: "the engine's reason".into(),
            data: data.clone(),
        };

        let ran = limit_when(Some(error)).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{data}");
        assert_eq!(ran.err, "error: the engine's reason\n");
    }
}

/// A fake whose `method` is refused with `kind`.
fn refusing(method: &'static str, kind: ErrorKind) -> Held {
    let first: Override = Arc::new(move |request: &Request| {
        (request.method == method).then(|| Err(RpcError::new(kind, "the engine's reason")))
    });
    Held::answering(jobs(), 100, first)
}

#[tokio::test]
async fn a_value_or_reference_refused_on_ls_show_or_config_exits_2() {
    let runs = [
        ("job.list", ErrorKind::InvalidParams, &["ls"][..]),
        ("job.get", ErrorKind::NotFound, &["show", "01J3"]),
        ("settings.get", ErrorKind::InvalidInput, &["config", "show"]),
    ];

    for (method, kind, args) in runs {
        let ran = refusing(method, kind).bitwire(args).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{args:?}");
        assert_eq!(ran.err, "error: the engine's reason\n", "{args:?}");
    }
}
