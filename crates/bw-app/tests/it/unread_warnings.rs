//! The engine outlives whoever reads its stderr: `bitwire` reads it only
//! until it ends. A stored response that no longer decodes is told among
//! the engine's warnings, which the process running it writes as it can,
//! so reading one in a process whose stderr nobody reads answers as usual.

use std::process::{Command, Stdio};
use std::sync::Arc;

use crate::support::faulty_state::FaultyState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, within};
use bw_app::AddJob;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::response::ProbeResponse;
use bw_testkit::fakes::MemoryState;

#[tokio::test(start_paused = true)]
#[ignore = "run by the test below as a process of its own"]
async fn a_corrupt_response_reads_as_absent_with_a_warning() {
    let read = within(read_a_corrupt_response()).await;
    read.expect("the read ends within the test's patience in paused time");
}

async fn read_a_corrupt_response() {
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

// The child's every wait is bounded in its own paused time, so it ends.
#[test]
fn a_corrupt_response_read_with_nobody_reading_stderr_answers() {
    let (reader, writer) = std::io::pipe().expect("a pipe");
    drop(reader);

    let output = Command::new(std::env::current_exe().expect("this test binary"))
        .args([
            "--exact",
            &reader_name(),
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .stdout(Stdio::piped())
        .stderr(writer)
        .output()
        .expect("run the reader");

    let said = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "the read ended with {}: {said}",
        output.status
    );
    assert!(
        said.contains("\ntest result: ok. 1 passed; 0 failed;"),
        "the reader did not run exactly once: {said}"
    );
}

fn reader_name() -> String {
    bw_testkit::executable::test_name(
        module_path!(),
        "a_corrupt_response_reads_as_absent_with_a_warning",
    )
}
