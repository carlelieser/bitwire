//! `StatePort` reads of many jobs named by id: the jobs that exist come
//! back in the order asked, with their checksums, past any limit on one
//! statement, and with what the store keeps beside their rows.

use std::sync::Arc;

use bw_core::checksum::{Checksum, ChecksumOrigin};
use bw_core::ids::JobId;
use bw_core::log::{LogEntry, LogEvent};
use bw_core::ports::{JobBelongings, JobRecord, ResourceRecord, SealedContext, StatePort, StateWrite};
use bw_core::response::ProbeResponse;
use bw_core::time::Timestamp;
use bw_core::torrent::{FilePriority, PieceSet, StoredMetainfo, TorrentProgress, TorrentRecord};

use super::state::{MAIN, commit, job, resource};

/// More than one statement's worth of ids in any store.
const MANY: u64 = 1_200;
const FIRST: u64 = 70_000;

pub async fn run(state: &dyn StatePort) {
    jobs_come_back_in_the_order_asked(state).await;
    belongings_come_back_whole(state).await;
}

async fn jobs_come_back_in_the_order_asked(state: &dyn StatePort) {
    let checksum = Checksum::from_text(&"ab".repeat(32), ChecksumOrigin::User).expect("SHA-256");
    let records: Vec<_> = (FIRST..FIRST + MANY)
        .map(|n| job(n, MAIN, "many", &format!("https://example.com/{n}")))
        .collect();
    let mut writes: Vec<StateWrite> = records.iter().cloned().map(StateWrite::put_job).collect();
    let last = records.last().expect("jobs").id;
    writes.push(StateWrite::PutChecksums {
        job: last,
        checksums: vec![checksum.clone()],
    });
    commit(state, writes).await;
    let missing = JobId::from_parts(9, 9);
    let mut asked: Vec<JobId> = records.iter().rev().map(|job| job.id).collect();
    asked.insert(1, missing);

    let read = state.jobs_by_ids(&asked).await.expect("read");

    let ids: Vec<JobId> = read.iter().map(|job| job.id).collect();
    asked.remove(1);
    assert_eq!(ids, asked, "the jobs that exist, in the order asked");
    assert_eq!(read[0].checksums, [checksum], "with their checksums");
    assert!(state.jobs_by_ids(&[]).await.expect("read").is_empty());
    let deletes = records.iter().map(|job| StateWrite::DeleteJob(job.id));
    commit(state, deletes.collect()).await;
}

async fn belongings_come_back_whole(state: &dyn StatePort) {
    let owner = job(FIRST + MANY, MAIN, "kept.iso", "https://example.com/kept.iso");
    let bare = job(FIRST + MANY + 1, MAIN, "bare.iso", "https://example.com/bare.iso");
    let part = resource(FIRST + MANY + 2, owner.id);
    let mut writes = vec![StateWrite::put_job(bare.clone())];
    writes.extend(kept_by(&owner, &part));
    commit(state, writes).await;

    let missing = JobId::from_parts(9, 9);
    let read = state
        .belongings(&[bare.id, missing, owner.id])
        .await
        .expect("read");

    let log = state.job_log(owner.id, None).await.expect("log").entries;
    assert_eq!(
        log.iter().map(|logged| &logged.entry).collect::<Vec<_>>(),
        [&entry()]
    );
    let expected = [
        empty(bare.id),
        JobBelongings {
            job: owner.id,
            resources: vec![part.clone()],
            segment_maps: vec![(part.id, vec![1, 2])],
            request_context: Some(sealed()),
            last_response: Some(response()),
            torrent: Some(kept_torrent()),
            torrent_progress: Some(kept_progress()),
            log,
        },
    ];
    assert_eq!(read, expected);
    let deletes = [owner.id, bare.id].map(StateWrite::DeleteJob);
    commit(state, deletes.into()).await;
}

/// `owner` with `part`, its map, a request context, a last response, one
/// log entry, and a torrent with its progress.
fn kept_by(owner: &JobRecord, part: &ResourceRecord) -> Vec<StateWrite> {
    vec![
        StateWrite::put_job(owner.clone()),
        StateWrite::PutResource(part.clone()),
        StateWrite::PutSegmentMap {
            resource: part.id,
            map: vec![1, 2],
        },
        StateWrite::PutRequestContext {
            job: owner.id,
            sealed: sealed(),
        },
        StateWrite::PutLastResponse {
            job: owner.id,
            response: response(),
        },
        StateWrite::AppendLog {
            job: owner.id,
            entry: entry(),
        },
        StateWrite::PutTorrent {
            job: owner.id,
            torrent: Box::new(kept_torrent()),
        },
        StateWrite::PutTorrentProgress {
            job: owner.id,
            progress: Box::new(kept_progress()),
        },
    ]
}

fn sealed() -> SealedContext {
    SealedContext {
        nonce: vec![7; 24],
        ciphertext: vec![7, 0, 7],
    }
}

fn response() -> ProbeResponse {
    ProbeResponse::capture(200, [("content-type", &b"text/plain"[..])])
}

fn entry() -> LogEntry {
    LogEntry {
        at: Timestamp(1_700_000_000),
        event: LogEvent::Added,
    }
}

fn empty(job: JobId) -> JobBelongings {
    JobBelongings {
        job,
        resources: Vec::new(),
        segment_maps: Vec::new(),
        request_context: None,
        last_response: None,
        torrent: None,
        torrent_progress: None,
        log: Vec::new(),
    }
}

fn kept_torrent() -> TorrentRecord {
    TorrentRecord {
        metainfo: Some(StoredMetainfo::Torrent(Arc::new(b"d4:infoe".to_vec()))),
        magnet: None,
        placed: vec!["a/b.iso".to_owned(), String::new()],
        priorities: vec![FilePriority::Skip, FilePriority::High],
    }
}

fn kept_progress() -> TorrentProgress {
    let mut have = PieceSet::empty(5);
    have.insert(2);
    TorrentProgress {
        have,
        uploaded: 7,
        downloaded: 9,
        ..TorrentProgress::default()
    }
}
