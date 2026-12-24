//! A removal against a job placing its file (ARCHITECTURE §9.2): a job
//! begins placing only under the jobs lock and while no batch has it
//! marked, and a batch waits for a job of its own that began first, so
//! each job is judged before its file exists or once it is complete.

use crate::remove_races::{add_to, gated};
use crate::support::{GatedProtocol, URL, folder, idle};
use bw_app::{Data, Group, Removal};
use bw_core::job::State;

const OTHER: &str = "https://example.com/files/other.bin";

const TRASH: Removal = Removal {
    data: Data::Delete,
    expect: None,
};

#[tokio::test(start_paused = true)]
async fn a_batch_waits_for_a_file_being_placed_and_takes_it_as_finished() {
    let (fixture, _port) = gated(GatedProtocol::held()).await;
    let id = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    fixture.storage.hold_next_finalize();
    fixture.protocol.release();
    fixture.storage.finalize_held().await;
    let engine = fixture.engine.clone();

    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], TRASH).await });
    idle().await;
    assert!(!removing.is_finished(), "the batch waits for the file");
    fixture.storage.release_finalize();
    let removed = removing.await.expect("task").expect("remove");

    let file = folder().join("file.bin");
    assert_eq!(removed.jobs.done, [id]);
    assert_eq!(removed.trashed, 1, "judged complete, its file went to the Trash");
    assert!(fixture.storage.trashed(&file).is_some());
    assert_eq!(fixture.storage.file(&file), None, "no file is left with no job");
}

#[tokio::test(start_paused = true)]
async fn a_job_marked_before_it_places_its_file_never_places_it() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let id = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.wait_for_state(id, State::Active).await;
    let engine = fixture.engine.clone();

    // The batch marks the job and waits at its read while the transfer
    // fetches the rest and comes to place its file.
    port.hold_next_read_of(id);
    let removing = tokio::spawn(async move { engine.remove_jobs(&[id], TRASH).await });
    port.read_held().await;
    fixture.protocol.release();
    idle().await;
    port.release();
    let removed = removing.await.expect("task").expect("remove");

    let file = folder().join("file.bin");
    assert_eq!(removed.jobs.done, [id]);
    assert_eq!(removed.trashed, 0, "taken unfinished");
    assert_eq!(
        fixture.storage.file(&file),
        None,
        "the part never became the file"
    );
    assert_eq!(
        fixture.storage.parts(),
        Vec::<std::path::PathBuf>::new(),
        "its part is deleted"
    );
}

#[tokio::test(start_paused = true)]
async fn a_batch_lets_go_only_of_the_marks_it_still_holds() {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let finished = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    fixture.protocol.release();
    fixture.wait_for_state(finished, State::Complete).await;
    fixture.protocol.hold();
    let running = fixture.engine.add(add_to(OTHER, None)).await.expect("add").id;
    fixture.wait_for_state(running, State::Active).await;

    // The first batch gives the running job back and works on the other's
    // file while a second batch marks the running job and waits at its read.
    fixture.storage.hold_next_trash();
    let finished_only = Removal {
        data: Data::Delete,
        expect: Some(Group::Finished),
    };
    let engine = fixture.engine.clone();
    let first = tokio::spawn(async move { engine.remove_jobs(&[finished, running], finished_only).await });
    fixture.storage.trash_held().await;
    port.hold_next_read_of(running);
    let engine = fixture.engine.clone();
    let second = tokio::spawn(async move { engine.remove_jobs(&[running], TRASH).await });
    port.read_held().await;
    fixture.storage.release_trash();
    first.await.expect("task").expect("remove");

    fixture.protocol.release();
    idle().await;
    let none = Vec::<std::path::PathBuf>::new();
    assert_eq!(fixture.storage.files(), none, "still marked, it places no file");
    port.release();
    let removed = second.await.expect("task").expect("remove");
    assert_eq!(removed.jobs.done, [running]);
    assert_eq!(fixture.storage.files(), none, "no file is left with no job");
}

/// Both orders, so the batch halts first the job that judges its file and
/// waits for the unmark in one, and the job that waits for it in the other.
#[tokio::test(start_paused = true)]
async fn a_batch_ends_while_its_first_job_waits_for_the_other_to_judge_its_file() {
    batch_of_two_judging(false).await;
}

#[tokio::test(start_paused = true)]
async fn a_batch_ends_while_its_last_job_waits_for_the_other_to_judge_its_file() {
    batch_of_two_judging(true).await;
}

async fn batch_of_two_judging(is_reversed: bool) {
    let (fixture, port) = gated(GatedProtocol::held()).await;
    let first = fixture.engine.add(add_to(URL, None)).await.expect("add").id;
    let second = fixture.engine.add(add_to(OTHER, None)).await.expect("add").id;
    fixture.wait_for_state(first, State::Active).await;
    fixture.wait_for_state(second, State::Active).await;
    let mut ids = vec![first, second];
    if is_reversed {
        ids.reverse();
    }
    let engine = fixture.engine.clone();

    // The batch marks both and waits at its read while both transfers end:
    // one judges its file and waits for the unmark, and the other waits
    // for it to be done judging.
    port.hold_next_read_of(first);
    let batch = ids.clone();
    let removing = tokio::spawn(async move { engine.remove_jobs(&batch, TRASH).await });
    port.read_held().await;
    fixture.protocol.release();
    idle().await;
    port.release();
    idle().await;

    assert!(
        removing.is_finished(),
        "the batch ends with nothing left to wait for"
    );
    let removed = removing.await.expect("task").expect("remove");
    assert_eq!(removed.jobs.done, ids);
    let none = Vec::<std::path::PathBuf>::new();
    assert_eq!(fixture.storage.files(), none, "no file is left with no job");
}
