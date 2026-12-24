//! A long removal against a stop and against new downloads (ARCHITECTURE
//! §9.2): a stop waits for the batch in hand and starts no other, and the
//! names of the jobs removed so far stay theirs from each batch's commit.

use std::sync::Arc;

use crate::support::gated_state::GatedState;
use crate::support::{Fixture, GatedProtocol, Setup, URL, active_job, folder, idle};
use bw_app::{AddJob, BATCH, Data, Group, Removal};
use bw_core::ids::{JobId, QueueId};
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_testkit::fakes::MemoryState;

/// Jobs numbered from 1 in `queue`, each in `state` and named
/// `file-{n}.bin`, put in the store at once.
async fn seeded(fixture: &Fixture, queue: QueueId, count: u64, state: State) -> Vec<JobId> {
    let records = (1..=count).map(|n| JobRecord {
        id: JobId::from_parts(n, u128::from(n)),
        name: format!("file-{n}.bin"),
        position: i64::try_from(n).expect("small"),
        state,
        ..active_job(queue)
    });
    let ids = records.clone().map(|job| job.id).collect();
    let writes = records.map(StateWrite::put_job).collect();
    fixture.state.commit(writes).await.expect("seed");
    ids
}

async fn gated() -> (Fixture, Arc<GatedState>) {
    let state = Arc::new(MemoryState::default());
    let port = Arc::new(GatedState::new(Arc::clone(&state)));
    let setup = Setup {
        state,
        ..Setup::default()
    };
    let fixture = Fixture::start_over(setup, GatedProtocol::open(), port.clone()).await;
    (fixture, port)
}

async fn rename(fixture: &Fixture, id: JobId, name: &str) {
    let renamed = JobRecord {
        name: name.to_owned(),
        ..fixture.engine.job(id).await.expect("job")
    };
    let writes = vec![StateWrite::put_job(renamed)];
    fixture.state.commit(writes).await.expect("name");
}

fn file(n: usize) -> std::path::PathBuf {
    folder().join(format!("file-{n}.bin"))
}

#[tokio::test(start_paused = true)]
async fn a_stop_during_a_removal_finishes_its_batch_and_starts_no_other() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let queue = fixture.engine.default_queue();
    let ids = seeded(&fixture, queue, BATCH as u64 + 1, State::Complete).await;
    (1..=ids.len()).for_each(|n| fixture.storage.put_file(file(n), b"done"));
    let removal = Removal {
        data: Data::Delete,
        expect: Some(Group::Finished),
    };
    let engine = fixture.engine.clone();

    // The call is cut short as a stopping server drops its connections,
    // while the first batch moves its first file to the Trash.
    fixture.storage.hold_next_trash();
    let removing = tokio::spawn(async move { engine.remove_jobs(&ids, removal).await });
    fixture.storage.trash_held().await;
    let engine = fixture.engine.clone();
    let stopping = tokio::spawn(async move { engine.stop().await });
    removing.abort();
    idle().await;
    assert!(!stopping.is_finished(), "the stop waits for the batch");
    fixture.storage.release_trash();
    stopping.await.expect("stop");

    let trashed = (1..=BATCH).filter(|n| fixture.storage.trashed(&file(*n)).is_some());
    assert_eq!(trashed.count(), BATCH, "the batch in hand finished");
    let setup = Setup {
        state: fixture.state.clone(),
        storage: fixture.storage.clone(),
        ..Setup::default()
    };
    let restarted = Fixture::start_with(setup, GatedProtocol::open()).await;
    let kept = restarted.engine.jobs().await.expect("jobs");
    assert_eq!(kept.len(), 1, "no later batch began");
    assert_eq!(
        restarted.storage.file(&file(BATCH + 1)).as_deref(),
        Some(&b"done"[..])
    );
}

#[tokio::test(start_paused = true)]
async fn a_name_a_removal_took_stays_its_own_until_undo_can_no_longer_bring_it_back() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let ids = seeded(&fixture, queue, BATCH as u64 + 1, paused).await;
    rename(&fixture, ids[0], "file.bin").await;
    let engine = fixture.engine.clone();
    let removal = Removal {
        data: Data::Keep,
        expect: None,
    };

    // A download of the same file is added between the two batches.
    port.hold_next_read_of(ids[BATCH]);
    let removing = tokio::spawn(async move { engine.remove_jobs(&ids, removal).await });
    port.read_held().await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let added = fixture.engine.add(add).await.expect("add");
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    assert_eq!(added.name, "file (1).bin", "the removed job keeps its name");
    let undo = removed.undo.expect("undo");
    let restored = fixture.engine.restore(undo).await.expect("restore");
    assert_eq!(restored.jobs[0].name, "file.bin");
}

#[tokio::test(start_paused = true)]
async fn a_stop_reports_only_the_file_work_whose_end_it_knows() {
    let fixture = Fixture::start(GatedProtocol::open()).await;
    let mut ids = Vec::new();
    for name in ["one", "two"] {
        let add = AddJob {
            input: Locator::parse(&format!("https://example.com/{name}.bin")).expect("URL"),
            directory: None,
            queue: None,
        };
        let id = fixture.engine.add(add).await.expect("add").id;
        fixture.wait_for_state(id, State::Complete).await;
        ids.push(id);
    }
    let trash = Removal {
        data: Data::Delete,
        expect: None,
    };
    fixture.storage.hold_next_trash();
    let engine = fixture.engine.clone();
    let asked = ids.clone();
    let removing = tokio::spawn(async move { engine.remove_jobs(&asked, trash).await });
    fixture.storage.trash_held().await;

    let engine = fixture.engine.clone();
    let stopping = tokio::spawn(async move { engine.stop().await });
    idle().await;
    assert!(!stopping.is_finished(), "the stop did not wait at all");
    tokio::time::advance(std::time::Duration::from_secs(3)).await;
    let stopped = tokio::time::timeout(std::time::Duration::from_secs(60), stopping).await;
    stopped.expect("the stop went on after its bound").expect("stop");
    let removed = removing.await.expect("task").expect("remove");

    assert_eq!(removed.jobs.done.len(), 2, "both left the list");
    let kept: Vec<_> = removed.data_kept.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        kept,
        [ids[1]],
        "only the file whose move never began surely stayed"
    );
    assert_eq!(removed.trashed, 0, "no move is known to have reached the Trash");
}

#[tokio::test(start_paused = true)]
async fn a_crash_between_a_commit_and_its_file_work_leaves_no_file_without_its_job() {
    let first = Fixture::start(GatedProtocol::open()).await;
    let add = AddJob {
        input: Locator::parse(URL).expect("URL"),
        directory: None,
        queue: None,
    };
    let id = first.engine.add(add).await.expect("add").id;
    let name = first.wait_for_state(id, State::Complete).await.name;
    first.storage.hold_next_trash();
    let engine = first.engine.clone();
    let removing = tokio::spawn(async move { engine.remove(id, Data::Delete).await });
    first.storage.trash_held().await;

    // The crash: a second engine starts on what the first left, with no
    // stop, while the first's file work never ends.
    removing.abort();
    let setup = Setup {
        state: Arc::clone(&first.state),
        storage: Arc::clone(&first.storage),
        ..Setup::default()
    };
    let second = Fixture::start_with(setup, GatedProtocol::open()).await;

    assert_eq!(second.engine.jobs().await.expect("jobs"), []);
    // The start finishes the move the first process owed.
    assert_eq!(
        second.storage.file(&folder().join(&name)),
        None,
        "no file is left with no job"
    );
    assert!(second.storage.trashed(&folder().join(&name)).is_some());
}

#[tokio::test(start_paused = true)]
async fn each_batch_reads_its_jobs_a_fixed_number_of_times() {
    let (fixture, port) = gated().await;
    let queue = fixture.engine.default_queue();
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let ids = seeded(&fixture, queue, 5 * BATCH as u64, paused).await;
    let keep = Removal {
        data: Data::Keep,
        expect: None,
    };
    idle().await;
    let before = port.job_reads();

    fixture.engine.remove_jobs(&ids, keep).await.expect("remove");
    idle().await;

    // Per batch: its jobs, again under the lock, their belongings, and the
    // scheduler's look at the list as the batch ends; never one per job.
    let reads = port.job_reads() - before;
    assert!(reads <= 5 * 4 + 10, "{reads} reads for 5 batches of 1,000");
}
