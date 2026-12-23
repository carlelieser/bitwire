//! The fake swarm meets the `SwarmPort` contract, and follows its script
//! one step per event.

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{
    Preallocate, StorageErrorKind, StoragePort, SwarmEvent, SwarmJob, SwarmPort, SwarmSession,
};
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};
use bw_testkit::contract;
use bw_testkit::fakes::{FakeSwarm, MemoryStorage, Script};
use bw_testkit::torrent::{TorrentBuilder, Version};
use futures_util::FutureExt as _;

const PIECE: u64 = 16 * 1024;

fn folder() -> PathBuf {
    std::env::temp_dir().join("swarm")
}

fn contents() -> Vec<Vec<u8>> {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    vec![first, second]
}

fn builder(version: Version) -> TorrentBuilder {
    let [first, second] = <[Vec<u8>; 2]>::try_from(contents()).expect("two files");
    TorrentBuilder::new("t", version)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
}

fn storage() -> Arc<MemoryStorage> {
    Arc::new(MemoryStorage::default().with_folder(folder()))
}

#[tokio::test]
async fn the_fake_swarm_meets_the_contract_for_every_version() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let swarm = FakeSwarm::default();
        let torrent = swarm.seed(&builder(version).build(), &contents(), Script::default());
        let fixture = contract::swarm::Fixture {
            torrent,
            contents: contents(),
            storage: storage(),
            folder: folder(),
        };
        contract::swarm::run(&swarm, &fixture).await;
    }
}

struct Joined {
    swarm: FakeSwarm,
    storage: Arc<MemoryStorage>,
    torrent: Arc<Metainfo>,
    parts: Vec<Option<PartHandle>>,
    session: Box<dyn SwarmSession>,
}

/// A part for each selected file.
async fn prepare(
    storage: &MemoryStorage,
    torrent: &Metainfo,
    priorities: &[FilePriority],
) -> Vec<Option<PartHandle>> {
    let mut parts = Vec::new();
    for (file, priority) in torrent.files().iter().zip(priorities) {
        if !priority.is_selected() {
            parts.push(None);
            continue;
        }
        let target = TargetPath::new(folder().join(&file.path[1])).expect("absolute");
        let part = storage.prepare(&target, Some(file.size), Preallocate::None).await;
        parts.push(Some(part.expect("prepare")));
    }
    parts
}

async fn join(script: Script, priorities: Vec<FilePriority>) -> Joined {
    let swarm = FakeSwarm::default();
    let torrent = swarm.seed(&builder(Version::V1).build(), &contents(), script);
    let storage = storage();
    let parts = prepare(&storage, &torrent, &priorities).await;
    let job = SwarmJob {
        job: JobId::from_parts(1, 1),
        info_hashes: torrent.info_hashes(),
        torrent: Some(Arc::clone(&torrent)),
        trackers: torrent.trackers().clone(),
        peers: Vec::new(),
        parts: parts.clone(),
        priorities,
        have: PieceSet::empty(u32::try_from(torrent.piece_count()).expect("few pieces")),
        down: None,
        up: None,
    };
    let session = swarm
        .join(job, Arc::clone(&storage) as Arc<dyn StoragePort>)
        .await
        .expect("join");
    Joined {
        swarm,
        storage,
        torrent,
        parts,
        session,
    }
}

/// Events up to the first that is not a piece or its stats; a session
/// still fetching after 100 events fails the test rather than hanging it.
async fn pieces(session: &mut dyn SwarmSession) -> (Vec<SwarmEvent>, SwarmEvent) {
    let mut seen = Vec::new();
    for _ in 0..100 {
        match session.next_event().await {
            SwarmEvent::Stats(_) => {}
            event @ (SwarmEvent::PieceVerified(_) | SwarmEvent::PieceFailed(_)) => seen.push(event),
            other => return (seen, other),
        }
    }
    panic!("still fetching after 100 events: {seen:?}");
}

#[tokio::test]
async fn a_corrupt_piece_fails_once_then_verifies() {
    let script = Script {
        corrupt: vec![1],
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]).await;
    let (seen, last) = pieces(joined.session.as_mut()).await;
    use SwarmEvent::{PieceFailed, PieceVerified};
    let expected = [
        PieceVerified(0),
        PieceFailed(1),
        PieceVerified(1),
        PieceVerified(2),
        PieceVerified(3),
    ];
    assert_eq!((seen.as_slice(), last), (&expected[..], SwarmEvent::Finished));
    let part = joined.parts[0].expect("a part");
    let read = joined.storage.read_at(&part, 0..40_000).await.expect("read");
    assert_eq!(
        read.as_ref(),
        contents()[0].as_slice(),
        "the bad bytes were written over"
    );
}

#[tokio::test]
async fn pieces_of_better_files_come_first() {
    let mut joined = join(Script::default(), vec![FilePriority::Low, FilePriority::High]).await;
    let (seen, _) = pieces(joined.session.as_mut()).await;
    let order: Vec<_> = seen
        .iter()
        .map(|event| match event {
            SwarmEvent::PieceVerified(piece) => *piece,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(order, [2, 3, 0, 1]);
}

#[tokio::test]
async fn skipped_files_are_never_fetched() {
    let mut joined = join(Script::default(), vec![FilePriority::Skip, FilePriority::High]).await;
    let (seen, last) = pieces(joined.session.as_mut()).await;
    // The second file starts in piece 2, which also holds the first's last bytes.
    let expected = [SwarmEvent::PieceVerified(2), SwarmEvent::PieceVerified(3)];
    assert_eq!((seen.as_slice(), last), (&expected[..], SwarmEvent::Finished));
    let part = joined.parts[1].expect("a part");
    let read = joined.storage.read_at(&part, 0..20_000).await.expect("read");
    assert_eq!(read.as_ref(), contents()[1].as_slice());
    joined
        .session
        .set_file_priorities(&[FilePriority::Low, FilePriority::High]);
    assert!(
        joined.session.next_event().now_or_never().is_none(),
        "no part, so nothing more to fetch"
    );
    assert_eq!(joined.swarm.told(JobId::from_parts(1, 1)).priorities.len(), 2);
}

#[tokio::test]
async fn a_scripted_failure_ends_the_session() {
    let script = Script {
        fail_after: Some(2),
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]).await;
    let (seen, last) = pieces(joined.session.as_mut()).await;
    assert_eq!(seen.len(), 2);
    assert!(matches!(last, SwarmEvent::Failed(_)), "{last:?}");
    assert!(
        joined.session.next_event().now_or_never().is_none(),
        "a failed session waits"
    );
}

#[tokio::test]
async fn a_full_disk_stops_the_session_with_the_storage_error() {
    let mut joined = join(Script::default(), vec![FilePriority::Normal; 2]).await;
    joined.storage.fill_disk();
    let (_, last) = pieces(joined.session.as_mut()).await;
    let SwarmEvent::StorageFailed(error) = last else {
        panic!("not a storage failure: {last:?}");
    };
    assert_eq!(error.kind, StorageErrorKind::NoSpace);
}

#[tokio::test]
async fn a_finished_session_uploads_under_its_rate_and_records_what_it_was_told() {
    let script = Script {
        upload_per_event: 5_000,
        ..Script::default()
    };
    let mut joined = join(script, vec![FilePriority::Normal; 2]).await;
    assert_eq!(pieces(joined.session.as_mut()).await.1, SwarmEvent::Finished);
    let SwarmEvent::Stats(stats) = joined.session.next_event().await else {
        panic!("no upload");
    };
    assert_eq!((stats.uploaded, stats.upload_rate), (5_000, 5_000));
    joined.session.set_rates(None, Some(1_000));
    let SwarmEvent::Stats(stats) = joined.session.next_event().await else {
        panic!("no upload");
    };
    assert_eq!(
        (stats.uploaded, stats.downloaded),
        (6_000, joined.torrent.total_size())
    );
    joined.session.set_rates(None, Some(0));
    assert!(
        joined.session.next_event().now_or_never().is_none(),
        "a rate of 0 uploads nothing"
    );
    let job = JobId::from_parts(1, 1);
    assert!(joined.swarm.told(job).is_live);
    joined.session.leave().await;
    let told = joined.swarm.told(job);
    assert_eq!((told.joins, told.is_live), (1, false));
    assert_eq!(told.rates, [(None, None), (None, Some(1_000)), (None, Some(0))]);
    assert!(!joined.swarm.is_any_live());
}
