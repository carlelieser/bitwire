//! `StatePort::jobs_sharing_hashes`: the jobs whose magnet link input
//! shares a hash with any one asked for, by position, found again after a
//! job write, and gone with their job.

use bw_core::ports::{JobRecord, StatePort, StateWrite};
use bw_core::torrent::InfoHashes;

use super::state::{MAIN, commit, job};

const V1: [u8; 20] = [0x11; 20];
const V2: [u8; 32] = [0x22; 32];
const OTHER_V2: [u8; 32] = [0x33; 32];

pub async fn run(state: &dyn StatePort) {
    let hybrid = job(90, MAIN, "hybrid", &hashes(Some(V1), Some(V2)).magnet());
    let v1_only = job(91, MAIN, "v1", &hashes(Some(V1), None).magnet());
    let other = job(92, MAIN, "other", &hashes(None, Some(OTHER_V2)).magnet());
    let web = job(93, MAIN, "web", "https://example.com/a.iso");
    let all = [&hybrid, &v1_only, &other, &web];
    commit(
        state,
        all.iter()
            .map(|job| StateWrite::put_job((*job).clone()))
            .collect(),
    )
    .await;

    let by_v1 = sharing(state, &[hashes(Some(V1), None)]).await;
    assert_eq!(
        by_v1,
        ids(&[&hybrid, &v1_only]),
        "a v1 link finds the hybrid and the v1 job"
    );
    let by_v2 = sharing(state, &[hashes(None, Some(V2))]).await;
    assert_eq!(by_v2, ids(&[&hybrid]), "a v2 link finds the hybrid");
    let crafted = sharing(state, &[hashes(Some(V1), Some(OTHER_V2))]).await;
    assert_eq!(
        crafted,
        ids(&[&hybrid, &v1_only, &other]),
        "each hash finds its jobs"
    );
    let moved = JobRecord {
        position: 99,
        ..hybrid.clone()
    };
    commit(state, vec![StateWrite::put_job(moved)]).await;
    let after_write = sharing(state, &[hashes(None, Some(V2))]).await;
    assert_eq!(after_write, ids(&[&hybrid]), "a job write keeps its hashes");

    let deletes = all.iter().map(|job| StateWrite::DeleteJob(job.id)).collect();
    commit(state, deletes).await;
    let gone = sharing(state, &[hashes(Some(V1), Some(V2))]).await;
    assert!(gone.is_empty(), "hashes go with their job");
}

fn hashes(v1: Option<[u8; 20]>, v2: Option<[u8; 32]>) -> InfoHashes {
    InfoHashes::new(v1, v2).expect("a hash")
}

fn ids(jobs: &[&JobRecord]) -> Vec<bw_core::ids::JobId> {
    jobs.iter().map(|job| job.id).collect()
}

async fn sharing(state: &dyn StatePort, hashes: &[InfoHashes]) -> Vec<bw_core::ids::JobId> {
    let found = state
        .jobs_sharing_hashes(hashes)
        .await
        .expect("jobs sharing hashes");
    found.into_iter().map(|job| job.id).collect()
}
