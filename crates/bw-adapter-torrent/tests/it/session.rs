//! Two libtorrent sessions on 127.0.0.1, with no discovery: the seeder's
//! pieces reach the leecher's parts through each one's core storage, for
//! v1, v2, and hybrid torrents; a full disk stops a torrent with the
//! storage's own error; and a session that ends, even mid-transfer, leaves
//! no thread or worker behind.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_adapter_torrent::session::{AddTorrent, Alert, Session, Settings, TorrentId};
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;

const PIECE: u64 = 16 * 1024;

fn contents() -> [Vec<u8>; 2] {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    [first, second]
}

fn torrent(version: Version) -> (Vec<u8>, Metainfo) {
    let [first, second] = contents();
    let bytes = TorrentBuilder::new("t", version)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
        .build();
    let metainfo = Metainfo::parse(&bytes).expect("the test torrent parses");
    (bytes, metainfo)
}

struct Side {
    storage: Arc<MemoryStorage>,
    parts: Vec<Option<PartHandle>>,
}

/// A part for every written file, holding its bytes when `is_full`.
async fn side(torrent: &Metainfo, folder: &Path, is_full: bool) -> Side {
    let storage = Arc::new(MemoryStorage::default().with_folder(folder));
    let mut parts = Vec::new();
    let mut written = contents().into_iter();
    for file in torrent.files() {
        if !file.is_written() {
            parts.push(None);
            continue;
        }
        let target = TargetPath::new(folder.join(file.path.join("_"))).expect("absolute");
        let part = storage
            .prepare(&target, Some(file.size), Preallocate::None)
            .await
            .expect("prepare");
        let data = written.next().expect("a content per written file");
        if is_full {
            storage
                .write_at(&part, 0, Bytes::from(data))
                .await
                .expect("the seeder's bytes are written");
        }
        parts.push(Some(part));
    }
    Side { storage, parts }
}

async fn add(
    session: &Session,
    bytes: &[u8],
    torrent: &Metainfo,
    side: &Side,
    have: &PieceSet,
    peers: &[SocketAddr],
) -> TorrentId {
    let priorities = vec![FilePriority::Normal; torrent.files().len()];
    let storage: Arc<dyn StoragePort> = side.storage.clone();
    session
        .add(AddTorrent {
            torrent: bytes,
            metainfo: torrent,
            parts: &side.parts,
            priorities: &priorities,
            have,
            peers,
            storage,
        })
        .await
        .expect("the torrent is added")
}

/// Waits, on alerts only, until every piece of `id` has finished in the
/// leecher; a piece that hashes wrong, or a torrent that stops on either
/// side, fails the test.
async fn finish(leecher: &Session, seeder: &Session, id: TorrentId, pieces: u32) {
    let mut finished = PieceSet::empty(pieces);
    while !finished.is_full() {
        let (alerts, is_leecher) = tokio::select! {
            alerts = leecher.alerts() => (alerts, true),
            alerts = seeder.alerts() => (alerts, false),
        };
        for alert in alerts {
            match alert {
                Alert::PieceFinished(torrent, piece) if is_leecher && torrent == id => {
                    finished.insert(piece);
                }
                Alert::HashFailed(_, piece) => panic!("piece {piece} hashed wrong"),
                Alert::Error(_, message) => panic!("a torrent stopped: {message}"),
                _ => {}
            }
        }
    }
}

async fn moves_between_two_sessions(version: Version) {
    let (bytes, torrent) = torrent(version);
    let pieces = u32::try_from(torrent.piece_count()).expect("few pieces");
    let seeder_side = side(&torrent, &PathBuf::from("/seed"), true).await;
    let leecher_side = side(&torrent, &PathBuf::from("/leech"), false).await;
    let seeder = Session::start(&Settings::loopback()).await.expect("starts");
    let leecher = Session::start(&Settings::loopback()).await.expect("starts");
    add(
        &seeder,
        &bytes,
        &torrent,
        &seeder_side,
        &PieceSet::full(pieces),
        &[],
    )
    .await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let id = add(
        &leecher,
        &bytes,
        &torrent,
        &leecher_side,
        &PieceSet::empty(pieces),
        &peers,
    )
    .await;

    finish(&leecher, &seeder, id, pieces).await;

    let [first, second] = contents();
    let written: Vec<_> = leecher_side.parts.iter().flatten().collect();
    for (part, expected) in written.into_iter().zip([first, second]) {
        let end = u64::try_from(expected.len()).expect("small");
        let got = leecher_side.storage.read_at(part, 0..end).await.expect("read");
        assert_eq!(got.as_ref(), expected.as_slice());
    }
    seeder.shutdown().await;
    leecher.shutdown().await;
    // Only the test holds the storages: libtorrent's thread, which owned the
    // sessions' hosts, and every disk worker have ended.
    assert_eq!(Arc::strong_count(&seeder_side.storage), 1);
    assert_eq!(Arc::strong_count(&leecher_side.storage), 1);
}

#[tokio::test]
async fn a_v1_torrent_moves_between_two_sessions() {
    moves_between_two_sessions(Version::V1).await;
}

#[tokio::test]
async fn a_v2_torrent_moves_between_two_sessions() {
    moves_between_two_sessions(Version::V2).await;
}

#[tokio::test]
async fn a_hybrid_torrent_moves_between_two_sessions() {
    moves_between_two_sessions(Version::Hybrid).await;
}

#[tokio::test]
async fn an_ended_session_leaves_nothing_running() {
    let (bytes, torrent) = torrent(Version::V1);
    let pieces = u32::try_from(torrent.piece_count()).expect("few pieces");
    let seeder_side = side(&torrent, &PathBuf::from("/seed"), true).await;
    let session = Session::start(&Settings::loopback()).await.expect("starts");
    add(
        &session,
        &bytes,
        &torrent,
        &seeder_side,
        &PieceSet::full(pieces),
        &[],
    )
    .await;

    session.shutdown().await;

    assert_eq!(Arc::strong_count(&seeder_side.storage), 1);
}

/// Starts a transfer from a full seeder to an empty leecher.
async fn transfer(
    version: Version,
    leecher_side: impl FnOnce(&Side),
) -> (Session, Session, Side, Side, TorrentId, Metainfo) {
    let (bytes, torrent) = torrent(version);
    let pieces = u32::try_from(torrent.piece_count()).expect("few pieces");
    let seeder_side = side(&torrent, &PathBuf::from("/seed"), true).await;
    let leeching = side(&torrent, &PathBuf::from("/leech"), false).await;
    leecher_side(&leeching);
    let seeder = Session::start(&Settings::loopback()).await.expect("starts");
    let leecher = Session::start(&Settings::loopback()).await.expect("starts");
    add(
        &seeder,
        &bytes,
        &torrent,
        &seeder_side,
        &PieceSet::full(pieces),
        &[],
    )
    .await;
    let port = seeder.listen_port().await.expect("listens");
    let peers = [SocketAddr::from(([127, 0, 0, 1], port))];
    let id = add(
        &leecher,
        &bytes,
        &torrent,
        &leeching,
        &PieceSet::empty(pieces),
        &peers,
    )
    .await;
    (seeder, leecher, seeder_side, leeching, id, torrent)
}

#[tokio::test]
async fn a_full_disk_stops_the_torrent_with_the_storages_error() {
    let (seeder, leecher, _, leeching, id, _) = transfer(Version::V1, |side| side.storage.fill_disk()).await;

    let stopped = loop {
        let alerts = leecher.alerts().await;
        if let Some(Alert::Error(torrent, _)) =
            alerts.into_iter().find(|alert| matches!(alert, Alert::Error(..)))
        {
            break torrent;
        }
    };

    assert_eq!(stopped, id);
    let failure = leecher.storage_failure(id).expect("the write failed");
    assert_eq!(failure.kind, StorageErrorKind::NoSpace);
    seeder.shutdown().await;
    leecher.shutdown().await;
    assert_eq!(Arc::strong_count(&leeching.storage), 1);
}

#[tokio::test]
async fn ending_a_session_mid_transfer_leaves_nothing_running() {
    let (seeder, leecher, seeding, leeching, id, _) = transfer(Version::Hybrid, |_| {}).await;
    loop {
        let alerts = leecher.alerts().await;
        if alerts
            .iter()
            .any(|alert| matches!(alert, Alert::PieceFinished(torrent, _) if *torrent == id))
        {
            break;
        }
    }

    leecher.shutdown().await;
    seeder.shutdown().await;

    assert_eq!(Arc::strong_count(&leeching.storage), 1);
    assert_eq!(Arc::strong_count(&seeding.storage), 1);
}
