//! A clean stop logs each job it leaves running as stopped, so the next
//! start queues them again without calling them interrupted.

mod support;

use std::sync::Arc;

use bw_app::AddJob;
use bw_core::job::State;
use bw_core::locator::Locator;
use bw_core::log::{LogEvent, LogLevel};
use bw_testkit::fakes::MemoryState;
use support::{BLOCK, Fixture, GatedProtocol, Setup, URL};

#[tokio::test(start_paused = true)]
async fn a_job_running_at_a_clean_stop_is_logged_as_stopped_not_interrupted() {
    let state = Arc::new(MemoryState::default());
    let fixture = Fixture::start_on(state.clone(), GatedProtocol::gated_at(BLOCK)).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for(id, |job| job.completed_bytes >= BLOCK).await;

    fixture.engine.stop().await;
    let again = Setup {
        state,
        storage: fixture.storage.clone(),
        ..Setup::default()
    };
    let restarted = Fixture::start_with(again, GatedProtocol::open()).await;
    restarted.wait_for_state(id, State::Complete).await;

    let logged = restarted.logged(id).await;
    assert!(logged.contains(&LogEvent::Stopped), "{logged:?}");
    assert!(!logged.contains(&LogEvent::Interrupted), "{logged:?}");
    assert_eq!(LogEvent::Stopped.level(), LogLevel::Info);
}
