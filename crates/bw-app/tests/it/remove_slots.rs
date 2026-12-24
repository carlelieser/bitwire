//! A removed running job's slot (ARCHITECTURE §9.2): it goes to the next
//! queued job once the batch has stopped the job, not once its files moved.

use crate::remove_races::{add_to, gated, one_slot_taken};
use crate::support::GatedProtocol;
use bw_app::{Data, Removal};
use bw_core::job::State;

const FINISHED: &str = "https://example.com/files/finished.bin";

#[tokio::test(start_paused = true)]
async fn a_slot_a_removed_job_frees_goes_on_while_its_batch_moves_files() {
    let (fixture, _port) = gated(GatedProtocol::held()).await;
    let finished = fixture.engine.add(add_to(FINISHED, None)).await.expect("add").id;
    fixture.protocol.release();
    fixture.wait_for_state(finished, State::Complete).await;
    fixture.protocol.hold();
    let (running, queued) = one_slot_taken(&fixture).await;

    fixture.storage.hold_next_trash();
    let trash = Removal {
        data: Data::Delete,
        expect: None,
    };
    let engine = fixture.engine.clone();
    let removing = tokio::spawn(async move { engine.remove_jobs(&[finished, running], trash).await });
    fixture.storage.trash_held().await;
    fixture.wait_for_state(queued, State::Active).await;
    fixture.storage.release_trash();

    let removed = removing.await.expect("task").expect("remove");
    assert_eq!(removed.jobs.done, [finished, running]);
}
