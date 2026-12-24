//! `StatePort` torrent jobs: a torrent and its progress read back exactly,
//! each needs its job, a later one replaces it but for the torrent's
//! priorities, a job write leaves them alone, priorities change alone and
//! only by their own write, they leave with the job, and a torrent job's
//! own options and seeding read back with its row.

use std::sync::Arc;
use std::time::Duration;

use bw_core::ids::JobId;
use bw_core::ports::{JobRecord, StateErrorKind, StatePort, StateWrite};
use bw_core::torrent::{
    FilePriority, PieceSet, Ratio, SeedLimit, SeedStop, Seeding, StoredMetainfo, SwarmOptions,
    TorrentProgress, TorrentRecord,
};

use super::state::{MAIN, commit, job};

const MAGNET: &str = "magnet:?xt=urn:btih:c9e15763f722f23e98a29decdfae341b98d53056";

pub async fn run(state: &dyn StatePort) {
    let owner = job(70, MAIN, "swarm", MAGNET);
    let orphan = state.commit(vec![put(owner.id, torrent(b"d4:infoe"))]).await;
    assert_eq!(
        orphan.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent),
        "a torrent needs its job"
    );
    let orphan = state.commit(vec![put_progress(owner.id, progress(3))]).await;
    assert_eq!(
        orphan.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent),
        "progress needs its job"
    );
    commit(state, vec![StateWrite::put_job(owner.clone())]).await;
    assert_eq!(
        read(state, owner.id).await,
        (None, None),
        "a job starts without either"
    );
    let unstored = state
        .commit(vec![put_priorities(owner.id, vec![FilePriority::High])])
        .await;
    assert_eq!(
        unstored.map_err(|error| error.kind),
        Err(StateErrorKind::MissingParent),
        "priorities need the job's torrent"
    );
    read_back_and_replaced(state, owner.id).await;
    kept_by_job_writes(state, &owner).await;
    priorities_change_alone(state, owner.id).await;
    left_with_the_job(state, &owner).await;
    options_read_back(state).await;
}

async fn left_with_the_job(state: &dyn StatePort, owner: &JobRecord) {
    commit(state, vec![StateWrite::DeleteJob(owner.id)]).await;
    assert_eq!(
        read(state, owner.id).await,
        (None, None),
        "both left with their job"
    );
    let file = torrent(b"d8:announce0:4:infod4:name1:aee");
    let restored = vec![StateWrite::put_job(owner.clone()), put(owner.id, file.clone())];
    commit(state, restored).await;
    assert_eq!(
        read(state, owner.id).await.0,
        Some(file),
        "a torrent put where none is stored keeps its priorities"
    );
    commit(state, vec![StateWrite::DeleteJob(owner.id)]).await;
}

async fn read_back_and_replaced(state: &dyn StatePort, id: JobId) {
    let waiting = TorrentRecord {
        metainfo: None,
        magnet: Some(format!("{MAGNET}&tr=udp%3A%2F%2Ftracker.example%3A80")),
        placed: Vec::new(),
        priorities: Vec::new(),
    };
    commit(
        state,
        vec![put(id, waiting.clone()), put_progress(id, progress(0))],
    )
    .await;
    assert_eq!(
        read(state, id).await,
        (Some(waiting), Some(progress(0))),
        "a magnet job without metadata reads back"
    );
    let info = TorrentRecord {
        metainfo: Some(StoredMetainfo::Info(Arc::new(b"d4:name1:ae".to_vec()))),
        magnet: None,
        placed: vec![String::new()],
        priorities: vec![FilePriority::Normal],
    };
    commit(state, vec![put(id, info.clone()), put_progress(id, progress(13))]).await;
    let replaced = TorrentRecord {
        priorities: Vec::new(),
        ..info
    };
    assert_eq!(
        read(state, id).await,
        (Some(replaced), Some(progress(13))),
        "later ones replace them, the stored priorities aside"
    );
    let file = torrent(b"d8:announce0:4:infod4:name1:aee");
    commit(state, vec![put_priorities(id, file.priorities.clone())]).await;
    commit(state, vec![put(id, file.clone())]).await;
    assert_eq!(read(state, id).await.0, Some(file), "a torrent file reads back");
}

async fn kept_by_job_writes(state: &dyn StatePort, owner: &JobRecord) {
    let moved = JobRecord {
        completed_bytes: 99,
        ..owner.clone()
    };
    commit(state, vec![StateWrite::put_job(moved)]).await;
    assert_eq!(
        read(state, owner.id).await.1,
        Some(progress(13)),
        "a job write leaves them alone"
    );
}

async fn priorities_change_alone(state: &dyn StatePort, id: JobId) {
    let stored = read(state, id).await;
    let selected = vec![FilePriority::Normal, FilePriority::Skip, FilePriority::High];
    commit(state, vec![put_priorities(id, selected.clone())]).await;
    let expected = TorrentRecord {
        priorities: selected.clone(),
        ..stored.0.clone().expect("a stored torrent")
    };
    assert_eq!(
        read(state, id).await,
        (Some(expected), stored.1.clone()),
        "a selection change rewrites the priorities and nothing else"
    );
    commit(state, vec![put_progress(id, progress(5))]).await;
    let priorities = read(state, id).await.0.map(|torrent| torrent.priorities);
    assert_eq!(
        priorities,
        Some(selected.clone()),
        "a checkpoint leaves the priorities alone"
    );
    commit(state, vec![put(id, stored.0.clone().expect("a stored torrent"))]).await;
    let expected = TorrentRecord {
        priorities: selected,
        ..stored.0.expect("a stored torrent")
    };
    assert_eq!(
        read(state, id).await.0,
        Some(expected),
        "a torrent write built from an older record leaves the selection alone"
    );
}

async fn options_read_back(state: &dyn StatePort) {
    let cases = [
        (SwarmOptions::default(), Some(Seeding::Active)),
        (
            SwarmOptions {
                seed_ratio: SeedLimit::At(Ratio::from_thousandths(2_500)),
                seed_time: SeedLimit::Unlimited,
                upload_limit: Some(64_000),
                is_sequential: true,
            },
            Some(Seeding::Stopped {
                reason: SeedStop::Ratio,
            }),
        ),
        (
            SwarmOptions {
                seed_ratio: SeedLimit::Unlimited,
                seed_time: SeedLimit::At(Duration::from_millis(90_061)),
                ..SwarmOptions::default()
            },
            Some(Seeding::Metered),
        ),
    ];
    for (n, (swarm, seeding)) in (71..).zip(cases) {
        let record = JobRecord {
            swarm,
            seeding,
            ..job(n, MAIN, "seeded", MAGNET)
        };
        commit(state, vec![StateWrite::put_job(record.clone())]).await;
        let read = state.job(record.id).await.expect("job");
        assert_eq!(read, Some(record.clone()), "a torrent job's options read back");
        commit(state, vec![StateWrite::DeleteJob(record.id)]).await;
    }
}

fn torrent(bytes: &[u8]) -> TorrentRecord {
    TorrentRecord {
        metainfo: Some(StoredMetainfo::Torrent(Arc::new(bytes.to_vec()))),
        magnet: None,
        placed: vec!["a/b c.iso".to_owned(), String::new(), "a/Ünï (1).txt".to_owned()],
        priorities: vec![FilePriority::Skip, FilePriority::High, FilePriority::Low],
    }
}

/// Progress over 13 pieces and three files, `held` of the pieces held.
fn progress(held: u32) -> TorrentProgress {
    let mut have = PieceSet::empty(13);
    (0..held).step_by(2).for_each(|piece| {
        have.insert(piece);
    });
    TorrentProgress {
        have,
        uploaded: 5 << 33,
        downloaded: u64::from(held) * 16_384,
        seeded_for: Duration::from_millis(1_234_567),
    }
}

fn put(job: JobId, torrent: TorrentRecord) -> StateWrite {
    StateWrite::PutTorrent {
        job,
        torrent: Box::new(torrent),
    }
}

fn put_progress(job: JobId, progress: TorrentProgress) -> StateWrite {
    StateWrite::PutTorrentProgress {
        job,
        progress: Box::new(progress),
    }
}

fn put_priorities(job: JobId, priorities: Vec<FilePriority>) -> StateWrite {
    StateWrite::PutTorrentPriorities { job, priorities }
}

async fn read(state: &dyn StatePort, job: JobId) -> (Option<TorrentRecord>, Option<TorrentProgress>) {
    let torrent = state.torrent(job).await.expect("torrent");
    let progress = state.torrent_progress(job).await.expect("torrent progress");
    (torrent, progress)
}
