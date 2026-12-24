//! `StatePort` owed file work: a row reads back exactly, outlives the
//! deletion of its job in the same batch, is replaced by a later one, is
//! listed by job id up to a limit, waits behind rows refused fewer times,
//! and is deleted alone.

use std::path::PathBuf;

use bw_core::ids::JobId;
use bw_core::ports::{FileWork, RemovalWork, StatePort, StateWrite};

use super::state::{MAIN, commit, job};

pub async fn run(state: &dyn StatePort) {
    assert_eq!(read(state, 10).await, Vec::new(), "none is owed at first");
    let gone = job(60, MAIN, "gone.iso", "https://example.com/gone.iso");
    commit(state, vec![StateWrite::put_job(gone.clone())]).await;
    let owed = trash(gone.id, "/downloads/gone.iso");
    let removal = vec![
        StateWrite::DeleteJob(gone.id),
        StateWrite::PutRemovalWork(owed.clone()),
    ];
    commit(state, removal).await;
    assert!(
        state.job(gone.id).await.expect("read").is_none(),
        "the job is gone"
    );
    assert_eq!(read(state, 10).await, [owed], "its work outlives it");

    let later = discard(gone.id, "/downloads/gone (1).iso");
    commit(state, vec![StateWrite::PutRemovalWork(later.clone())]).await;
    assert_eq!(
        read(state, 10).await,
        std::slice::from_ref(&later),
        "a later row replaces it"
    );
    listed_by_job_up_to_a_limit(state, &later).await;
}

async fn listed_by_job_up_to_a_limit(state: &dyn StatePort, first: &RemovalWork) {
    let rows: Vec<RemovalWork> = (61..=63)
        .map(|n| trash(job_id(n), &format!("/d/{n}.bin")))
        .collect();
    let puts = rows
        .iter()
        .rev()
        .cloned()
        .map(StateWrite::PutRemovalWork)
        .collect();
    commit(state, puts).await;
    assert_eq!(
        read(state, 2).await,
        [first.clone(), rows[0].clone()],
        "the first by job id"
    );
    commit(state, vec![StateWrite::DeleteRemovalWork(first.job)]).await;
    assert_eq!(read(state, 10).await, rows, "one is deleted alone");
    commit(state, vec![StateWrite::DeleteRemovalWork(first.job)]).await;
    assert_eq!(read(state, 10).await, rows, "a row already gone deletes nothing");
    refused_rows_wait_behind(state, &rows).await;
}

async fn refused_rows_wait_behind(state: &dyn StatePort, rows: &[RemovalWork]) {
    let [one, two, three] = rows else {
        panic!("three rows");
    };
    let refusals = [one.job, one.job, two.job, job_id(64)];
    let refusals = refusals.map(StateWrite::RefuseRemovalWork).to_vec();
    commit(state, refusals).await;
    let order = [three.clone(), two.clone(), one.clone()];
    assert_eq!(
        read(state, 10).await,
        order,
        "fewer refusals first, then by job id"
    );
    assert_eq!(
        read(state, 1).await,
        std::slice::from_ref(three),
        "the limit takes the fewest"
    );
    commit(state, vec![StateWrite::PutRemovalWork(one.clone())]).await;
    let order = [one.clone(), three.clone(), two.clone()];
    assert_eq!(read(state, 10).await, order, "a row put again is untried");
}

async fn read(state: &dyn StatePort, limit: usize) -> Vec<RemovalWork> {
    state.removal_work(limit).await.expect("read owed work")
}

fn job_id(n: u64) -> JobId {
    JobId::from_parts(n, u128::from(n))
}

fn trash(job: JobId, path: &str) -> RemovalWork {
    let work = FileWork::Trash(PathBuf::from(path));
    RemovalWork { job, work }
}

fn discard(job: JobId, path: &str) -> RemovalWork {
    let work = FileWork::Discard(PathBuf::from(path));
    RemovalWork { job, work }
}
