//! A fake swarm joined for one job, and the steps tests take with it.

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StoragePort, SwarmEvent, SwarmJob, SwarmPort, SwarmSession};
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};
use bw_testkit::fakes::{FakeSwarm, MemoryStorage, Script, WatchedStorage};
use bw_testkit::torrent::{TorrentBuilder, Version};
use futures_util::FutureExt as _;

pub const PIECE: u64 = 16 * 1024;
pub const JOB: JobId = JobId::from_parts(1, 1);

pub fn folder() -> PathBuf {
    std::env::temp_dir().join("swarm")
}

pub fn contents() -> Vec<Vec<u8>> {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    vec![first, second]
}

pub fn builder(version: Version) -> TorrentBuilder {
    let [first, second] = <[Vec<u8>; 2]>::try_from(contents()).expect("two files");
    TorrentBuilder::new("t", version)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
}

pub fn storage() -> Arc<MemoryStorage> {
    Arc::new(MemoryStorage::default().with_folder(folder()))
}

/// The next event, which the fake has at once.
pub fn event(session: &mut dyn SwarmSession) -> SwarmEvent {
    session
        .next_event()
        .now_or_never()
        .expect("the fake answers at once")
}

pub struct Joined {
    pub swarm: FakeSwarm,
    pub storage: Arc<WatchedStorage>,
    pub torrent: Arc<Metainfo>,
    pub parts: Vec<Option<PartHandle>>,
    pub session: Box<dyn SwarmSession>,
}

/// A part for each selected file.
pub async fn prepare(
    storage: &dyn StoragePort,
    torrent: &Metainfo,
    priorities: &[FilePriority],
) -> Vec<Option<PartHandle>> {
    let mut parts = Vec::new();
    for (index, (file, priority)) in torrent.files().iter().zip(priorities).enumerate() {
        if !priority.is_selected() {
            parts.push(None);
            continue;
        }
        let target = TargetPath::new(folder().join(torrent.path(index)[1])).expect("absolute");
        let part = storage.prepare(&target, Some(file.size), Preallocate::None).await;
        parts.push(Some(part.expect("prepare")));
    }
    parts
}

pub fn job(torrent: &Arc<Metainfo>, parts: &[Option<PartHandle>], priorities: Vec<FilePriority>) -> SwarmJob {
    SwarmJob {
        job: JOB,
        info_hashes: torrent.info_hashes(),
        torrent: Some(Arc::clone(torrent)),
        parts: parts.to_vec(),
        part_store: None,
        priorities,
        have: PieceSet::empty(u32::try_from(torrent.piece_count()).expect("few pieces")),
        down: None,
        up: None,
        is_discovery_allowed: true,
    }
}

pub async fn join_with(swarm: FakeSwarm, torrent: Arc<Metainfo>, priorities: Vec<FilePriority>) -> Joined {
    let storage = WatchedStorage::new(storage());
    let parts = prepare(storage.as_ref(), &torrent, &priorities).await;
    let job = job(&torrent, &parts, priorities);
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

pub fn join(script: Script, priorities: Vec<FilePriority>) -> Joined {
    let swarm = FakeSwarm::default();
    let torrent = swarm.seed(&builder(Version::V1).build(), &contents(), script);
    join_with(swarm, torrent, priorities)
        .now_or_never()
        .expect("joins at once")
}

/// Events up to the first that is not a piece, its durability, or its
/// stats; a session still fetching after 100 events fails the test.
pub fn pieces(session: &mut dyn SwarmSession) -> (Vec<SwarmEvent>, SwarmEvent) {
    let mut seen = Vec::new();
    for _ in 0..100 {
        match event(session) {
            SwarmEvent::Stats(_) | SwarmEvent::Durable { .. } => {}
            event @ (SwarmEvent::PieceVerified(_) | SwarmEvent::PieceFailed(_)) => seen.push(event),
            other => return (seen, other),
        }
    }
    panic!("still fetching after 100 events: {seen:?}");
}

pub fn read(joined: &Joined, file: usize, length: u64) -> Vec<u8> {
    let part = joined.parts[file].expect("a part");
    let read = joined
        .storage
        .read_at(&part, 0..length)
        .now_or_never()
        .expect("at once");
    read.expect("read").to_vec()
}
