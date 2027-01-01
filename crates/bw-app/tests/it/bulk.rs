use std::path::PathBuf;
use std::sync::Arc;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, active_job, body, folder};
use bw_app::{AddJob, AppError, BATCH, Data, Group, NewQueue, Refused, Removal, Skip, Skipped};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{
    DomainEvent, JobRecord, JobScheduling, JobSource, JobStatus, StatePort, StateWrite, StorageErrorKind,
};
use bw_testkit::fakes::MemoryState;

fn skipped(job: JobId, reason: Skip) -> Skipped {
    Skipped { job, reason }
}

async fn seeded(fixture: &Fixture, queue: QueueId, states: &[State]) -> Vec<JobId> {
    let records = states.iter().zip(1_u64..).map(|(state, n)| JobRecord {
        id: JobId::from_parts(n, u128::from(n)),
        source: JobSource {
            name: format!("file-{n}.bin"),
            ..active_job(queue).source
        },
        scheduling: JobScheduling {
            position: i64::try_from(n).expect("small"),
            ..active_job(queue).scheduling
        },
        status: JobStatus {
            state: *state,
            ..active_job(queue).status
        },
        ..active_job(queue)
    });
    let ids = records.clone().map(|job| job.id).collect();
    let writes = records.map(StateWrite::put_job).collect();
    fixture.state.commit(writes).await.expect("seed");
    ids
}

fn paused() -> State {
    State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    }
}

async fn finished(fixture: &Fixture) -> JobId {
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = fixture.engine.add(add).await.expect("add").id;
    fixture.wait_for_state(id, State::Complete).await;
    id
}

fn file() -> PathBuf {
    folder().join("file.bin")
}

#[tokio::test(start_paused = true)]
async fn each_command_skips_the_jobs_it_cannot_change() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let queue = fixture.engine.default_queue();
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let states = [paused(), failed, State::Complete];
    let [held, failed, complete] = seeded(&fixture, queue, &states).await[..] else {
        unreachable!("three jobs");
    };
    let gone = JobId::from_parts(9, 9);
    let engine = &fixture.engine;

    let paused = engine.pause_jobs(&[complete, gone]).await.expect("pause");
    let resumed = engine.resume_jobs(&[held, complete]).await.expect("resume");
    let retried = engine.retry_jobs(&[complete, failed], true).await.expect("retry");
    let forgotten = engine.forget_jobs(&[gone, complete]).await.expect("forget");

    let not_allowed = skipped(complete, Skip::NotAllowed);
    assert_eq!(paused.skipped, [not_allowed, skipped(gone, Skip::Gone)]);
    assert!(paused.done.is_empty());
    assert_eq!(resumed.done.iter().map(|job| job.id).collect::<Vec<_>>(), [held]);
    assert_eq!(resumed.skipped, [not_allowed]);
    assert_eq!(
        retried.done.iter().map(|job| job.id).collect::<Vec<_>>(),
        [failed]
    );
    assert_eq!(retried.skipped, [not_allowed]);
    assert_eq!(
        (forgotten.done, forgotten.skipped),
        (vec![complete], vec![skipped(gone, Skip::Gone)])
    );
}

#[tokio::test(start_paused = true)]
async fn a_job_that_finished_since_the_client_saw_it_keeps_its_file() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let id = finished(&fixture).await;
    let removal = |expect| Removal {
        data: Data::Delete,
        expect: Some(expect),
    };

    let kept = fixture
        .engine
        .remove_jobs(&[id], removal(Group::Unfinished))
        .await
        .expect("remove");

    assert_eq!(
        (kept.jobs.skipped, kept.trashed),
        (vec![skipped(id, Skip::StateChanged)], 0)
    );
    assert_eq!(fixture.storage.file(&file()).as_deref(), Some(&body()[..]));
    let removed = fixture
        .engine
        .remove_jobs(&[id], removal(Group::Finished))
        .await
        .expect("remove");
    assert_eq!((removed.jobs.done, removed.trashed), (vec![id], 1));
    assert_eq!(fixture.storage.trashed(&file()).as_deref(), Some(&body()[..]));
}

#[tokio::test(start_paused = true)]
async fn a_job_another_call_names_midway_is_left_to_the_first_call() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let (first, second) = (finished(&fixture).await, finished(&fixture).await);
    let engine = fixture.engine.clone();
    let removal = Removal {
        data: Data::Delete,
        expect: Some(Group::Finished),
    };

    // The removal marks both jobs, then waits at its read of the first
    // while another call names the second, which it leaves to the first.
    port.hold_next_read_of(first);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[second, first], removal).await });
    port.read_held().await;
    let other = fixture.engine.remove(second, Data::KeepFinished).await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert!(matches!(other, Err(AppError::NotAllowed { .. })), "{other:?}");
    assert_eq!(removed.jobs.done, [second, first]);
    let undo = removed.undo.expect("the removed jobs can come back");
    let restored = fixture.engine.restore(undo).await.expect("restore");
    assert_eq!(
        restored.jobs.iter().map(|job| job.id).collect::<Vec<_>>(),
        [second, first]
    );
}

#[tokio::test(start_paused = true)]
async fn a_file_that_will_not_go_to_the_trash_stays_and_its_job_can_come_back() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let (first, second) = (finished(&fixture).await, finished(&fixture).await);
    fixture.storage.fail_next("trash");
    let removal = Removal {
        data: Data::Delete,
        expect: None,
    };

    let removed = fixture
        .engine
        .remove_jobs(&[first, second], removal)
        .await
        .expect("remove");

    assert_eq!(removed.jobs.done, [first, second]);
    assert_eq!(removed.data_kept, [(first, StorageErrorKind::Other)]);
    assert_eq!((removed.trashed, removed.jobs.skipped.len()), (1, 0));
    assert_eq!(fixture.storage.file(&file()).as_deref(), Some(&body()[..]));
    let undo = removed.undo.expect("both can come back");
    let restored = fixture.engine.restore(undo).await.expect("restore");
    assert_eq!(restored.jobs.len(), 2);
    assert!(restored.files_not_restored.is_empty(), "{restored:?}");
}

#[tokio::test(start_paused = true)]
async fn a_refused_batch_fails_the_call_only_when_nothing_changed() {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    let queue = fixture.engine.default_queue();
    let states = vec![paused(); BATCH + 1];
    let ids = seeded(&fixture, queue, &states).await;
    let last = ids[BATCH];
    port.refuse_batches_with(move |write| matches!(write, StateWrite::DeleteJob(id) if *id == last));
    let removal = Removal {
        data: Data::Keep,
        expect: None,
    };

    let refused = fixture.engine.remove_jobs(&ids[BATCH..], removal).await;
    let mut warnings = fixture.engine.warnings();
    let removed = fixture.engine.remove_jobs(&ids, removal).await.expect("remove");

    assert!(
        refused.is_err(),
        "nothing changed, so the call fails: {refused:?}"
    );
    assert_eq!(removed.jobs.done, ids[..BATCH]);
    assert_eq!(
        removed.jobs.skipped,
        [skipped(last, Skip::Failed(Refused::Store))]
    );
    assert!(removed.undo.is_some(), "what was removed can come back");
    let warning = warnings.try_recv().expect("the failure is logged");
    assert_eq!(warning, "1 jobs skipped: their batch failed (the state store)");
    assert!(warnings.try_recv().is_err(), "once per call");
}

#[tokio::test(start_paused = true)]
async fn a_hundred_thousand_jobs_pause_in_one_call_and_each_change_is_published() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let held = NewQueue {
        name: "Held".to_owned(),
        max_active: 1,
        directory: None,
        download_limit: None,
    };
    let queue = fixture.engine.create_queue(held).await.expect("queue").id;
    fixture.engine.pause_queue(queue).await.expect("pause queue");
    let states = vec![State::Queued; 100_000];
    let ids = seeded(&fixture, queue, &states).await;

    let paused = fixture.engine.pause_jobs(&ids).await.expect("pause");

    assert_eq!(paused.done.len(), ids.len());
    assert!(paused.skipped.is_empty());
    let is_paused = |event: &DomainEvent| matches!(event, DomainEvent::JobState { current, .. } if *current == self::paused());
    let published = fixture
        .events
        .events()
        .iter()
        .filter(|event| is_paused(event))
        .count();
    assert_eq!(published, ids.len());
}
