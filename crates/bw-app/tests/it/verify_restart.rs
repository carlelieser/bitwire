//! The one automatic restart after a mismatch (ARCHITECTURE §7.6) is
//! counted on the job, so later probes and engine restarts do not grant
//! another, and a digest the first file failed stays enforced.

use std::sync::Arc;

use crate::support::served::{Fixture, Served, Setup, UNIT, body, checksum, stopped_at};
use crate::support::within;
use bw_core::checksum::Digest;
use bw_core::job::{Failure, JobErrorKind, State};
use bw_testkit::fakes::FNV1A_64;

fn wrong(byte: u8) -> Digest {
    Digest::from_bytes(vec![byte; 8])
}

fn mismatch() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::ChecksumMismatch,
        failed_step: None,
    })
}

#[tokio::test(start_paused = true)]
async fn a_server_reporting_a_new_wrong_digest_each_probe_fails_after_one_restart() {
    let protocol = Arc::new(Served {
        expires_after: 2,
        later_digests: Some(vec![checksum(FNV1A_64.clone(), wrong(1))]),
        ..Served::new(body(UNIT), vec![checksum(FNV1A_64.clone(), wrong(0))])
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch());
    assert_eq!(protocol.downloads(), 2, "one automatic restart");
}

#[tokio::test(start_paused = true)]
async fn a_digest_the_first_file_failed_stays_enforced_when_the_server_drops_it() {
    let protocol = Arc::new(Served {
        later_digests: Some(Vec::new()),
        ..Served::new(body(UNIT), vec![checksum(FNV1A_64.clone(), wrong(0))])
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;

    let id = fixture.add().await;
    let failed = fixture.settled(id).await;

    assert_eq!(failed.state, mismatch());
    assert_eq!(
        fixture.storage.file(&fixture.target()),
        None,
        "the file was placed"
    );
}

#[tokio::test(start_paused = true)]
async fn the_download_after_a_restart_reads_as_not_yet_verified() {
    let protocol = Arc::new(Served {
        gate_at: UNIT / 2,
        gate_downloads_from: 1,
        ..Served::new(body(UNIT), vec![checksum(FNV1A_64.clone(), wrong(0))])
    });
    let fixture = Fixture::start(Setup::new(protocol.clone())).await;
    let id = fixture.add().await;
    let mut reached = protocol.reached.subscribe();
    let is_reached = within(reached.wait_for(|is_held| *is_held)).await.is_some();
    assert!(is_reached, "the second download never started");

    let downloading = fixture.engine.job(id).await.expect("job");

    assert_eq!(downloading.checksums[0].actual, None, "still shown as a mismatch");
    assert_eq!(downloading.mismatch_restarts, 1);
}

#[tokio::test(start_paused = true)]
async fn a_restart_is_remembered_across_an_engine_restart() {
    let digests = vec![checksum(FNV1A_64.clone(), wrong(0))];
    let (id, state, storage) = stopped_at(Served {
        gate_at: 2 * UNIT,
        gate_downloads_from: 1,
        ..Served::new(body(4 * UNIT), digests.clone())
    })
    .await;

    // A second restart would probe again and find the link expired.
    let open = Arc::new(Served {
        expires_after: 1,
        ..Served::new(body(4 * UNIT), digests)
    });
    let second = Fixture::start(Setup {
        state,
        storage,
        ..Setup::new(open.clone())
    })
    .await;
    let failed = second.settled(id).await;

    assert_eq!(failed.state, mismatch());
    assert_eq!(open.downloads(), 0, "the new engine restarted the download again");
}
