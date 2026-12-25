//! Waiting for an engine this run started, in paused time: the poll, the
//! tries, and the deadlines, and how an engine that ended is told.

use crate::support;

use std::sync::Arc;
use std::time::Duration;

use crate::support::Ran;
use crate::support::launcher::{DEADLINES, Scripted, get, get_verbose, start};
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

    assert_eq!(
        began.elapsed(),
        Duration::from_secs(4),
        "four polls a second apart"
    );
    assert_eq!((ran.code, ran.out.as_str()), (3, ""));
    let endpoint = bw_rpc_client::location::endpoint(&data);
    let shown = match endpoint {
        bw_core::paths::Endpoint::Socket(path) => path.display().to_string(),
        bw_core::paths::Endpoint::Pipe(name) => name,
    };
    assert_eq!(
        ran.err,
        format!("error: the engine didn't listen at {shown} within 4 s\n")
    );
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
        serve(
            &data,
            "old",
            rotating_to("new", failing_with("the call after hello")),
        );

        let ran = get_paused(&data, start(Scripted::Nothing, 3)).await;

        assert_eq!((ran.code, ran.err.as_str()), (1, "error: the call after hello\n"));
    }

    // The fake refuses every token, so only the tries running out can end the wait.
    #[tokio::test(start_paused = true)]
    async fn a_token_the_engine_always_refuses_ends_the_wait_with_exit_3() {
        let dir = tempfile::tempdir().expect("temp dir");
        let data = dir.path().join("data");
        let (heard, methods) = std::sync::mpsc::channel();
        let refusing = Arc::new(move |request: &bw_core::api::Request, _: &std::path::Path| {
            heard.send(request.method.clone()).expect("the test is listening");
            let refused = bw_core::api::RpcError::new(
                bw_core::api::ErrorKind::Unauthorized,
                "the token is not this engine's",
            );
            Some(bw_core::api::Response::failure(request.id.clone(), refused))
        });
        let socket = serve(&data, "t", refusing);

        let ran = get_paused(&data, start(Scripted::Nothing, 3)).await;

        let expected = format!(
            "error: the engine at {} refused the access token\n",
            socket.display()
        );
        assert_eq!((ran.code, ran.out.as_str(), ran.err), (3, "", expected));
        let after_hello: Vec<String> = methods
            .try_iter()
            .filter(|method| method != "api.hello")
            .collect();
        assert!(
            after_hello.is_empty(),
            "calls after a refused hello: {after_hello:?}"
        );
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
        let expected = format!(
            "error: the engine at {} got no answer within 5 s\n",
            socket.display()
        );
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

fn ended(code: i32, said: &str) -> Scripted {
    Scripted::Ends(bitwire::Exited {
        code: Some(code),
        said: said.to_owned(),
    })
}

fn shown(endpoint: bw_core::paths::Endpoint) -> String {
    match endpoint {
        bw_core::paths::Endpoint::Socket(path) => path.display().to_string(),
        bw_core::paths::Endpoint::Pipe(name) => name,
    }
}

/// What `bitwired` says when it refuses `connections.per_job` in
/// `/x/config.toml`: the marked line, then the refusal and a notice about
/// a file it does not read for a person.
fn refused_settings() -> String {
    let refused = bw_core::exit::Refused {
        kind: Some(bw_core::exit::Refusal::InvalidSettings),
        reason: "/x/config.toml: connections.per_job must be from 1 to 32".into(),
    };
    format!(
        "{}\nbitwired: invalid settings: /x/config.toml: connections.per_job must be from 1 to 32\n\
         bitwired: notice: /d/config.toml is not read; settings come from /x/config.toml\n",
        refused.line()
    )
}

const REFUSED_SETTINGS: &str = "error: the engine didn't start: it refused its settings: \
     /x/config.toml: connections.per_job must be from 1 to 32\n\
     hint: correct the setting it names, then run the command again.\n";

#[tokio::test(start_paused = true)]
async fn an_engine_that_refuses_its_settings_ends_the_wait_with_its_marked_reason() {
    let dir = tempfile::tempdir().expect("temp dir");
    let began = Instant::now();

    let ran = get_paused(
        &dir.path().join("data"),
        start(ended(78, &refused_settings()), 10),
    )
    .await;

    assert_eq!(began.elapsed(), Duration::from_secs(1), "seen at the first poll");
    assert_eq!((ran.code, ran.err.as_str()), (3, REFUSED_SETTINGS));
}

#[tokio::test(start_paused = true)]
async fn a_refused_data_folder_is_the_product_owners_sentence_naming_the_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let said = "bitwired: refused: {\"kind\":\"data_folder_not_private\",\"reason\":\"Permission denied (os error 13)\"}\n\
                bitwired: the data folder is refused (data_folder_not_private): Permission denied (os error 13)\n";

    let ran = get_paused(&data, start(ended(81, said), 10)).await;

    let sentence = format!(
        "error: Bitwire didn't start because it couldn't make its data folder, {}, private to your account: Permission denied (os error 13).\n",
        data.display()
    );
    assert_eq!((ran.code, ran.err), (3, sentence));
}

#[tokio::test(start_paused = true)]
async fn what_else_the_engine_said_is_shown_with_verbose() {
    let dir = tempfile::tempdir().expect("temp dir");
    let refusing = start(ended(78, &refused_settings()), 10);

    let ran = tokio::time::timeout(BOUND, get_verbose(&dir.path().join("data"), refusing)).await;

    let ran = ran.expect("the run ends by its own deadlines");
    let notes = "bitwire: the engine said: invalid settings: /x/config.toml: connections.per_job must be from 1 to 32\n\
         bitwire: the engine said: notice: /d/config.toml is not read; settings come from /x/config.toml\n";
    assert_eq!((ran.code, ran.err), (3, format!("{notes}{REFUSED_SETTINGS}")));
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_ends_without_a_word_is_told_by_its_status() {
    let dir = tempfile::tempdir().expect("temp dir");

    let policy = get_paused(&dir.path().join("a"), start(ended(79, ""), 10)).await;
    let other = get_paused(&dir.path().join("b"), start(ended(1, "\n"), 10)).await;

    assert_eq!(
        policy.err,
        "error: the engine didn't start: the managed policy can't be applied (exit status 79)\n\
         hint: ask your administrator to fix the managed policy.\n"
    );
    assert_eq!(
        other.err,
        "error: the engine didn't start: it stopped (exit status 1)\n"
    );
    assert_eq!((policy.code, other.code), (3, 3));
}

#[tokio::test(start_paused = true)]
async fn an_engine_that_holds_the_folder_but_never_listens_is_named() {
    let dir = tempfile::tempdir().expect("temp dir");
    let data = dir.path().join("data");
    let said = "bitwired: another engine is already running with the data folder\n";
    let began = Instant::now();

    let ran = get_paused(&data, start(ended(3, said), 3)).await;

    assert_eq!(
        began.elapsed(),
        Duration::from_secs(3),
        "another engine may yet listen"
    );
    let endpoint = shown(bw_rpc_client::location::endpoint(&data));
    let held = format!(
        "error: an engine holds {} but does not listen at {endpoint}\n",
        data.display()
    );
    assert_eq!(ran.code, 3);
    assert_eq!(
        ran.err,
        format!("{held}hint: stop that engine, then run the command again.\n")
    );
}

#[cfg(unix)]
mod a_real_process {
    use std::path::{Path, PathBuf};

    use bitwire::{Launch, Launched, Process};
    use bw_core::location::Location;
    use bw_rpc_client::start::StartError;

    use super::*;

    /// A stand-in for `bitwired`: a script with `body`.
    pub fn script(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("bitwired");
        bw_testkit::executable::write_executable(&path, &format!("#!/bin/sh\n{body}\n"));
        path
    }

    /// Starts the program and returns once it has ended, so the first poll
    /// sees how.
    struct Ended(Process);

    impl Launch for Ended {
        async fn launch(&self, location: &Location) -> Result<Box<dyn Launched>, StartError> {
            let mut engine = self.0.spawn(location)?;
            engine.wait().expect("wait for the stand-in");
            Ok(Box::new(engine))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_refusal_the_engine_marked_on_stderr_is_the_reason() {
        let dir = tempfile::tempdir().expect("temp dir");
        let said = refused_settings().replace('\'', "'\\''");
        let program = script(dir.path(), &format!("printf '%s' '{said}' >&2\nexit 78"));

        let ran = get_paused(&dir.path().join("data"), start(Ended(Process::new(program)), 3)).await;

        assert_eq!((ran.code, ran.err.as_str()), (3, REFUSED_SETTINGS));
    }
}
