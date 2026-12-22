//! The engine outlives whoever reads its stderr: `bitwire` reads it only
//! until it ends. A stored response that no longer decodes is told among
//! the engine's warnings, which the process running it writes as it can,
//! so reading one in a process whose stderr nobody reads answers as usual.

mod support;

use std::process::{Command, Stdio};
use std::sync::Arc;

use bw_app::AddJob;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::response::ProbeResponse;
use bw_testkit::fakes::MemoryState;
use support::faulty_state::FaultyState;
use support::{Fixture, GatedProtocol, Setup, URL};

const READER: &str = "a_corrupt_response_reads_as_absent_with_a_warning";

#[tokio::test(start_paused = true)]
#[ignore = "run by the test below as a process of its own"]
async fn a_corrupt_response_reads_as_absent_with_a_warning() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::corrupting_last_responses(Arc::clone(&state)));
    let setup = Setup {
        state: Arc::clone(&state),
        ..Setup::default()
    };
    let protocol = GatedProtocol::open();
    protocol.answer_with(ProbeResponse::capture(
        206,
        [("content-type", &b"text/plain"[..])],
    ));
    let fixture = Fixture::start_over(setup, protocol, port).await;
    let input = Locator::parse(URL).expect("fixture URL");
    let add = AddJob {
        input,
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    let mut warnings = fixture.engine.warnings();

    let response = fixture.engine.last_response(id).await.expect("read");

    assert_eq!(response, None);
    let warning = warnings.try_recv().expect("a warning");
    assert!(warning.contains(&id.to_string()), "{warning}");
}

#[test]
fn a_corrupt_response_read_with_nobody_reading_stderr_answers() {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);

    let status = Command::new(std::env::current_exe().expect("this test binary"))
        .args(["--exact", READER, "--ignored", "--nocapture", "--test-threads=1"])
        .stdout(Stdio::null())
        .stderr(writer)
        .status()
        .expect("run the reader");

    assert!(status.success(), "the read ended with {status}");
}
