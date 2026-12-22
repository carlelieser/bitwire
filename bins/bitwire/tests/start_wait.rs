//! Waiting for an engine this run started, in paused time: the poll, the
//! tries, and the deadlines.

mod support;

use std::sync::Arc;
use std::time::Duration;

use support::Ran;
use support::launcher::{DEADLINES, Scripted, get, start};
use tokio::time::Instant;

/// Far past every deadline and poll here, so a run that would wait for
/// ever fails instead; in paused time it costs nothing.
const BOUND: Duration = Duration::from_secs(3_600);

async fn get_paused<L: bitwire::Launch>(data_dir: &std::path::Path, start: bitwire::Start<L>) -> Ran {
    let ran = tokio::time::timeout(BOUND, get(data_dir, start)).await;
    ran.expect("the run ends by its own deadlines")
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_never_listens_is_tried_exactly_the_given_times() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let began = Instant::now();

    let ran = get_paused(&data, start(Scripted::Nothing, 4)).await;

    assert_eq!(began.elapsed(), Duration::from_secs(4), "four polls a second apart");
    assert_eq!((ran.code, ran.out.as_str()), (3, ""));
    let endpoint = bw_rpc_client::location::endpoint(&data);
    let shown = match endpoint {
        bw_core::paths::Endpoint::Socket(path) => path.display().to_string(),
        bw_core::paths::Endpoint::Pipe(name) => name,
    };
    assert_eq!(ran.err, format!("error: the engine didn't listen at {shown} within 4 s\n"));
}

#[cfg(unix)]
mod over_the_wire {
    use super::*;
    use support::fake::{failing_with, rotating_to, serve, welcome};

    // The fake rotates the token on disk before it answers the refused hello,
    // so the next try reads the new one whatever the order of the tasks.
    #[tokio::test(start_paused = true)]
    async fn a_token_the_engine_rotated_since_it_was_read_is_read_again() {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        serve(&data, "old", rotating_to("new", failing_with("the call after hello")));

        let ran = get_paused(&data, start(Scripted::Nothing, 3)).await;

        assert_eq!((ran.code, ran.err.as_str()), (1, "error: the call after hello\n"));
    }

    // Nothing ever answers, so only the deadline can end the wait.
    #[tokio::test(start_paused = true)]
    async fn a_silent_hello_fails_at_its_deadline() {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        let socket = serve(&data, "t", Arc::new(|_, _| None));
        let began = Instant::now();

        let ran = get_paused(&data, start(Scripted::Nothing, 3)).await;

        assert_eq!(began.elapsed(), DEADLINES.connect);
        let expected = format!("error: the engine at {} got no answer within 5 s\n", socket.display());
        assert_eq!((ran.code, ran.err), (3, expected));
    }

    #[tokio::test(start_paused = true)]
    async fn a_silent_call_fails_at_its_deadline() {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        let answer = Arc::new(|request: &bw_core::api::Request, _: &std::path::Path| {
            (request.method == "api.hello").then(|| welcome(request))
        });
        serve(&data, "t", answer);
        let began = Instant::now();

        let ran = get_paused(&data, start(Scripted::Nothing, 3)).await;

        assert_eq!(began.elapsed(), DEADLINES.call);
        assert_eq!(
            (ran.code, ran.err.as_str()),
            (3, "error: settings.get got no answer within 30 s\n")
        );
    }
}
