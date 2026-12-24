//! A warning the engine sends before its host asks for them is not lost:
//! the first receiver holds every line since the engine was created.

use std::sync::Arc;

use crate::support::faulty_state::FaultyState;
use crate::support::owed::{owe_trash, start_again};
use crate::support::{Fixture, GatedProtocol, Setup, URL, folder};
use bw_app::AddJob;
use bw_core::ids::JobId;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::response::ProbeResponse;
use bw_testkit::fakes::MemoryState;
use tokio::sync::broadcast::error::TryRecvError;

/// The most lines the engine keeps for a receiver that has not read.
const KEPT: usize = 16;

/// An engine whose job's last response never decodes, so each read of it
/// is one warning, and nobody has asked for the warnings yet.
async fn unread_engine() -> (Fixture, JobId) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(FaultyState::corrupting_last_responses(Arc::clone(&state)));
    let setup = Setup {
        state,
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
    (fixture, id)
}

async fn read_responses(fixture: &Fixture, id: JobId, times: usize) {
    for _ in 0..times {
        let response = fixture.engine.last_response(id).await.expect("read");
        assert_eq!(response, None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_warning_sent_before_the_first_call_reaches_the_first_caller() {
    let (fixture, id) = unread_engine().await;
    read_responses(&fixture, id, 1).await;

    let mut warnings = fixture.engine.warnings();

    let warning = warnings.try_recv().expect("the early warning");
    assert!(warning.contains(&id.to_string()), "{warning}");
}

#[tokio::test(start_paused = true)]
async fn a_second_caller_gets_no_old_lines() {
    let (fixture, id) = unread_engine().await;
    read_responses(&fixture, id, 1).await;
    let _first = fixture.engine.warnings();

    let mut second = fixture.engine.warnings();

    assert!(matches!(second.try_recv(), Err(TryRecvError::Empty)));
    read_responses(&fixture, id, 1).await;
    assert!(second.try_recv().is_ok(), "a line sent after the call");
}

#[tokio::test(start_paused = true)]
async fn lines_past_the_kept_count_reach_the_first_caller_as_a_lag() {
    let (fixture, id) = unread_engine().await;
    let lost = 3;
    read_responses(&fixture, id, KEPT + lost).await;

    let mut warnings = fixture.engine.warnings();

    assert!(matches!(
        warnings.try_recv(),
        Err(TryRecvError::Lagged(missed)) if missed == lost as u64
    ));
    for _ in 0..KEPT {
        assert!(warnings.try_recv().is_ok(), "a kept line");
    }
    assert!(matches!(warnings.try_recv(), Err(TryRecvError::Empty)));
}

/// The start's line on owed removal work is sent outside `Jobs`, before
/// the host can ask (A-66, A-84).
#[tokio::test(start_paused = true)]
async fn the_line_a_start_writes_on_owed_work_reaches_the_first_caller() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let file = folder().join("stuck.bin");
    fixture.storage.put_file(&file, b"stuck");
    owe_trash(&fixture, 1, file).await;
    fixture.storage.fail_next("trash");
    let again = start_again(&fixture).await;

    let mut warnings = again.engine.warnings();

    let line = warnings.try_recv().expect("the start's line");
    assert_eq!(Some(line), again.engine.owed_at_start().warning());
}
