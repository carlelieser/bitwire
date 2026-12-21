//! `StatePort` checksums: they read back in order with the resource each
//! names, are replaced only by their own write, and leave with their job.

use bw_core::checksum::{Algorithm, Checksum, ChecksumOrigin, ChecksumScope, Digest};
use bw_core::ports::{StatePort, StateWrite};
use bw_core::time::Timestamp;

use super::state::{MAIN, commit, job, resource};

pub async fn run(state: &dyn StatePort) {
    checksums_read_back_in_order(state).await;
    a_job_write_leaves_the_checksums_alone(state).await;
}

fn two_checksums() -> Vec<Checksum> {
    let mut mismatched = Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256");
    mismatched.actual = Some(Digest::from_bytes(vec![0xcd; 32]));
    let mut piece = Checksum {
        algorithm: Algorithm::from_name("xxh3"),
        expected: Digest::from_bytes(vec![0, 0xff]),
        scope: ChecksumScope::Range(64..128),
        resource: None,
        origin: ChecksumOrigin::Plugin,
        actual: None,
        verified_at: None,
    };
    piece.verified_at = Some(Timestamp(1_700_000_040));
    vec![mismatched, piece]
}

async fn checksums_read_back_in_order(state: &dyn StatePort) {
    let checked = job(33, MAIN, "checked.iso", "https://example.com/checked.iso");
    let file = resource(34, checked.id);
    let mut checksums = two_checksums();
    checksums[1].resource = Some(file.id);
    commit(
        state,
        vec![
            StateWrite::put_job(checked.clone()),
            StateWrite::PutResource(file),
            StateWrite::PutChecksums {
                job: checked.id,
                checksums: checksums.clone(),
            },
        ],
    )
    .await;

    let stored = state.job(checked.id).await.expect("job");
    assert_eq!(
        stored.map(|job| job.checksums),
        Some(checksums.clone()),
        "checksums did not read back"
    );
    checksums.truncate(1);
    let replace = StateWrite::PutChecksums {
        job: checked.id,
        checksums: checksums.clone(),
    };
    commit(state, vec![replace]).await;
    let listed = state.jobs(Some(MAIN)).await.expect("jobs");
    let stored = listed
        .iter()
        .find(|job| job.id == checked.id)
        .map(|job| &job.checksums);
    assert_eq!(stored, Some(&checksums), "replaced checksums kept old ones");
    commit(state, vec![StateWrite::DeleteJob(checked.id)]).await;
}

async fn a_job_write_leaves_the_checksums_alone(state: &dyn StatePort) {
    let mut checked = job(35, MAIN, "kept.iso", "https://example.com/kept.iso");
    let put = StateWrite::PutChecksums {
        job: checked.id,
        checksums: two_checksums(),
    };
    commit(state, vec![StateWrite::put_job(checked.clone()), put]).await;

    checked.completed_bytes += 1;
    commit(state, vec![StateWrite::put_job(checked.clone())]).await;

    let stored = state.job(checked.id).await.expect("job").expect("kept");
    assert_eq!(stored.completed_bytes, checked.completed_bytes);
    assert_eq!(
        stored.checksums,
        two_checksums(),
        "a job write rewrote its checksums"
    );
    commit(state, vec![StateWrite::DeleteJob(checked.id)]).await;
    commit(state, vec![StateWrite::put_job(checked.clone())]).await;
    let again = state.job(checked.id).await.expect("job").expect("added again");
    assert_eq!(again.checksums, Vec::new(), "checksums outlived their job");
    commit(state, vec![StateWrite::DeleteJob(checked.id)]).await;
}
