//! Keyed adds through the engine (ARCHITECTURE §9.2): two adds of one row
//! at once add one job, `Engine::add` answers a same add with its job, and
//! a folder that is not valid Unicode holds no key.

use std::sync::Arc;
use std::time::Duration;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL};
use bw_app::{AddJob, AppError, NewJob};
use bw_core::add_key::AddKey;
use bw_core::api::add::OnDuplicate;
use bw_core::locator::Locator;
use bw_testkit::fakes::MemoryState;

fn keyed(directory: Option<std::path::PathBuf>) -> NewJob {
    let job = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory,
        queue: None,
    };
    NewJob {
        key: AddKey::parse("0f1e2d3c4b5a69788796a5b4c3d2e1f0"),
        ..job.into()
    }
}

/// Returns once every task waits: paused time moves only then, so a task
/// spawned before has run up to whatever it waits on.
async fn every_task_waits() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

#[tokio::test(start_paused = true)]
async fn two_adds_of_one_row_at_once_add_one_job_and_answer_it_twice() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::held(), port.clone()).await;
    port.hold_next_inputs_read();
    let engine = fixture.engine.clone();
    let first = tokio::spawn(async move { engine.add_all(vec![keyed(None)], OnDuplicate::Error).await });
    port.read_held().await;
    let engine = fixture.engine.clone();
    let second = tokio::spawn(async move { engine.add_all(vec![keyed(None)], OnDuplicate::Error).await });
    every_task_waits().await;
    port.release();

    let first = first.await.expect("first add").expect("added");
    let second = second.await.expect("second add");

    let id = first.jobs.first().map(|job| job.id).expect("a job");
    assert_eq!(second.map(|added| added.same_add), Ok(vec![(0, id)]));
}

#[tokio::test(start_paused = true)]
async fn an_add_of_a_row_already_added_answers_its_job() {
    let fixture = Fixture::start(GatedProtocol::held()).await;
    let added = fixture.engine.add(keyed(None)).await.expect("add");

    let again: Result<_, AppError> = fixture.engine.add(keyed(None)).await;

    assert_eq!(again.map(|job| job.id), Ok(added.id));
}

/// A folder that is not valid Unicode is refused before its row's key is
/// held (#598), so the key stays free for the row given again.
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_row_whose_folder_text_cannot_hold_is_refused_before_its_key_is_held() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    let fixture = Fixture::start(GatedProtocol::held()).await;
    let unreadable = PathBuf::from(OsStr::from_bytes(b"/d/\xff"));
    let refused = fixture.engine.add(keyed(Some(unreadable))).await;

    let again = fixture.engine.add(keyed(Some(crate::support::folder()))).await;

    assert!(
        matches!(refused, Err(AppError::FolderNotUnicode(_))),
        "{refused:?}"
    );
    assert!(again.is_ok(), "{again:?}");
}
