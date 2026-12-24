//! What a command that changes downloads exits with when the engine
//! refuses a call or does not answer it (ARCHITECTURE §10.2): one mapping
//! from the error's typed kind, whatever the command.

use std::path::Path;
use std::sync::Arc;

use bw_core::api::{ErrorKind, Request, Response, RpcError};

use crate::support::fake::{serve, welcome};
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
