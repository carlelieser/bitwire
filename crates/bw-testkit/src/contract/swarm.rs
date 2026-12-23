//! `SwarmPort`: a session joined with a torrent and a part for each file
//! fetches every piece into those parts and finishes; one joined holding
//! every piece finishes without fetching; one joined without metadata is
//! given the torrent's.

use std::path::PathBuf;
use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StoragePort, SwarmEvent, SwarmJob, SwarmPort, SwarmSession};
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};

/// A torrent the swarm can fetch, and where its files go.
pub struct Fixture {
    pub torrent: Arc<Metainfo>,
    /// The bytes of each written file, in the torrent's order.
    pub contents: Vec<Vec<u8>>,
    pub storage: Arc<dyn StoragePort>,
    /// An existing, empty, absolute folder of `storage`.
    pub folder: PathBuf,
}

pub async fn run(port: &dyn SwarmPort, fixture: &Fixture) {
    let parts = prepare(fixture).await;
    fetches_every_piece_into_the_parts(port, fixture, &parts).await;
    holding_every_piece_finishes_without_fetching(port, fixture, &parts).await;
    joining_without_metadata_is_given_it(port, fixture).await;
}

fn job(fixture: &Fixture, parts: &[Option<PartHandle>], have: PieceSet) -> SwarmJob {
    let torrent = &fixture.torrent;
    SwarmJob {
        job: JobId::from_parts(1, 1),
        info_hashes: torrent.info_hashes(),
        torrent: Some(Arc::clone(torrent)),
        trackers: torrent.trackers().clone(),
        peers: Vec::new(),
        parts: parts.to_vec(),
        priorities: vec![FilePriority::Normal; torrent.files().len()],
        have,
        down: None,
        up: None,
    }
}

async fn prepare(fixture: &Fixture) -> Vec<Option<PartHandle>> {
    let mut parts = Vec::new();
    for file in fixture.torrent.files() {
        if !file.is_written() {
            parts.push(None);
            continue;
        }
        let target = TargetPath::new(fixture.folder.join(file.path.join("_"))).expect("an absolute folder");
        let prepared = fixture
            .storage
            .prepare(&target, Some(file.size), Preallocate::None);
        parts.push(Some(prepared.await.expect("prepare")));
    }
    parts
}

/// The next event that is not `Stats`.
async fn next(session: &mut dyn SwarmSession) -> SwarmEvent {
    loop {
        match session.next_event().await {
            SwarmEvent::Stats(_) => {}
            event => return event,
        }
    }
}

async fn fetches_every_piece_into_the_parts(
    port: &dyn SwarmPort,
    fixture: &Fixture,
    parts: &[Option<PartHandle>],
) {
    let count = u32::try_from(fixture.torrent.piece_count()).expect("bounded piece count");
    let joined = port.join(
        job(fixture, parts, PieceSet::empty(count)),
        Arc::clone(&fixture.storage),
    );
    let mut session = joined
        .await
        .unwrap_or_else(|error| panic!("join failed: {error}"));
    let verified = fetch_all(session.as_mut(), count).await;
    session.leave().await;
    assert!(
        verified.is_full(),
        "finished holding {} of {count} pieces",
        verified.count()
    );
    let written = parts.iter().flatten().zip(&fixture.contents);
    for (part, content) in written {
        let read = fixture.storage.read_at(part, 0..content.len() as u64).await;
        assert_eq!(
            read.expect("read_at").as_ref(),
            content.as_slice(),
            "a file holds other bytes"
        );
    }
}

/// The pieces verified until `Finished`. A piece may fail and come again,
/// but not without end.
async fn fetch_all(session: &mut dyn SwarmSession, count: u32) -> PieceSet {
    let mut verified = PieceSet::empty(count);
    for _ in 0..=4 * count {
        match next(session).await {
            SwarmEvent::PieceVerified(piece) => {
                assert!(verified.insert(piece), "piece {piece} verified twice")
            }
            SwarmEvent::PieceFailed(_) => {}
            SwarmEvent::Finished => return verified,
            other => panic!("unexpected event while fetching: {other:?}"),
        }
    }
    panic!("no Finished after {} pieces", verified.count());
}

async fn holding_every_piece_finishes_without_fetching(
    port: &dyn SwarmPort,
    fixture: &Fixture,
    parts: &[Option<PartHandle>],
) {
    let count = u32::try_from(fixture.torrent.piece_count()).expect("bounded piece count");
    let joined = port.join(
        job(fixture, parts, PieceSet::full(count)),
        Arc::clone(&fixture.storage),
    );
    let mut session = joined
        .await
        .unwrap_or_else(|error| panic!("join failed: {error}"));
    let event = next(session.as_mut()).await;
    assert_eq!(event, SwarmEvent::Finished, "a complete job fetched again");
    session.leave().await;
}

async fn joining_without_metadata_is_given_it(port: &dyn SwarmPort, fixture: &Fixture) {
    let mut job = job(fixture, &[], PieceSet::empty(0));
    job.torrent = None;
    job.priorities.clear();
    let joined = port.join(job, Arc::clone(&fixture.storage));
    let mut session = joined
        .await
        .unwrap_or_else(|error| panic!("join failed: {error}"));
    let SwarmEvent::Metadata(torrent) = next(session.as_mut()).await else {
        panic!("a session without metadata was not given it");
    };
    assert!(
        torrent
            .info_hashes()
            .is_same_torrent(&fixture.torrent.info_hashes()),
        "metadata of another torrent"
    );
    assert_eq!(
        torrent.files(),
        fixture.torrent.files(),
        "metadata with other files"
    );
    session.leave().await;
}
