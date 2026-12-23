//! Libtorrent sessions on 127.0.0.1 with no discovery, the torrents they
//! move, and waits bounded by the sessions' own ticks: a broken session
//! fails a test instead of hanging it.

use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use bw_adapter_torrent::session::{AddTorrent, Alert, Session, Settings, TorrentId};
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{ClockPort, Preallocate, StoragePort};
use bw_core::time::Timestamp;
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};
use bw_testkit::fakes::{ManualClock, MemoryStorage, WatchedStorage};
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;

pub const PIECE: u64 = 16 * 1024;
/// The ticks a wait may last before the test fails: a minute at the
/// loopback settings' tick.
pub const MAX_TICKS: u32 = 600;

pub fn contents() -> [Vec<u8>; 2] {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    [first, second]
}

pub fn torrent(version: Version) -> Metainfo {
    let [first, second] = contents();
    let bytes = TorrentBuilder::new("t", version)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
        .build();
    Metainfo::parse(&bytes).expect("the test torrent parses")
}

/// A torrent of one file in `pieces` pieces, and the file's bytes.
pub fn large_torrent(pieces: u64) -> (Metainfo, Vec<u8>) {
    let data: Vec<u8> = (0..pieces * PIECE).map(|index| (index % 241) as u8).collect();
    let bytes = TorrentBuilder::new("large", Version::V1)
        .piece_length(PIECE)
        .file(&["a"], data.clone())
        .build();
    (Metainfo::parse(&bytes).expect("the test torrent parses"), data)
}

/// A clock that stands still: no torrent's `Stats` comes from a session
/// on it.
pub fn clock() -> Arc<dyn ClockPort> {
    manual_clock()
}

/// A clock the test moves.
pub fn manual_clock() -> Arc<ManualClock> {
    Arc::new(ManualClock::new(Timestamp(0)))
}

/// Counts a tick of a wait for `what`; past [`MAX_TICKS`] the test fails.
pub fn tick(ticks: &mut u32, what: &str) {
    *ticks += 1;
    assert!(*ticks < MAX_TICKS, "no {what} after {MAX_TICKS} ticks");
}

/// The first alert of `session` that `found` picks, within the bound.
pub async fn until<T>(session: &Session, what: &str, mut found: impl FnMut(&Alert) -> Option<T>) -> T {
    let mut ticks = 0;
    loop {
        for alert in session.alerts().await {
            if alert == Alert::Tick {
                tick(&mut ticks, what);
            } else if let Some(value) = found(&alert) {
                return value;
            }
        }
    }
}

/// Waits for `event`, within [`MAX_TICKS`] ticks of a session of its own:
/// for what no session under test can count, such as its own end.
pub async fn within_ticks<T>(what: &str, event: impl Future<Output = T>) -> T {
    let ticker = Session::start(&Settings::loopback(), clock())
        .await
        .expect("starts");
    let mut ticks = 0;
    tokio::pin!(event);
    loop {
        tokio::select! {
            value = &mut event => break value,
            alerts = ticker.alerts() => {
                for _ in alerts.iter().filter(|alert| **alert == Alert::Tick) {
                    tick(&mut ticks, what);
                }
            }
        }
    }
}

/// One session's copy of the torrent: its storage, a part for every
/// written file, and the pieces it holds.
pub struct Side {
    pub torrent: Metainfo,
    pub storage: Arc<MemoryStorage>,
    /// What the session is given: `storage`, watched.
    pub watched: Arc<WatchedStorage>,
    pub parts: Vec<Option<PartHandle>>,
    pub have: PieceSet,
    pub priorities: Vec<FilePriority>,
    /// Whether DHT, PEX and LSD may be used from the start.
    pub is_discovery_allowed: bool,
}

impl Side {
    /// Parts under `folder` for the test torrent, holding every byte when
    /// `is_full`.
    pub async fn new(torrent: Metainfo, folder: &str, is_full: bool) -> Self {
        Self::holding(torrent, folder, is_full.then(|| contents().to_vec())).await
    }

    /// Parts under `folder`, holding `contents`, one per written file, if
    /// given.
    pub async fn holding(torrent: Metainfo, folder: &str, contents: Option<Vec<Vec<u8>>>) -> Self {
        let storage = Arc::new(MemoryStorage::default().with_folder(folder));
        let is_full = contents.is_some();
        let mut parts = Vec::new();
        let mut written = contents.unwrap_or_default().into_iter();
        for (index, file) in torrent.files().iter().enumerate() {
            if !file.is_written() {
                parts.push(None);
                continue;
            }
            let target =
                TargetPath::new(PathBuf::from(folder).join(torrent.path(index).join("_"))).expect("absolute");
            let part = storage.prepare(&target, Some(file.size), Preallocate::None).await;
            let part = part.expect("prepare");
            if let Some(data) = written.next() {
                let written = storage.write_at(&part, 0, Bytes::from(data)).await;
                written.expect("the seeder's bytes are written");
            }
            parts.push(Some(part));
        }
        let pieces = u32::try_from(torrent.piece_count()).expect("few pieces");
        let have = match is_full {
            true => PieceSet::full(pieces),
            false => PieceSet::empty(pieces),
        };
        let priorities = vec![FilePriority::Normal; torrent.files().len()];
        Self {
            priorities,
            is_discovery_allowed: true,
            torrent,
            watched: WatchedStorage::new(storage.clone()),
            storage,
            parts,
            have,
        }
    }

    pub fn pieces(&self) -> u32 {
        self.have.len()
    }

    /// What adding the torrent with `peers` asks, every file at normal
    /// priority.
    pub fn request<'a>(&'a self, peers: &'a [SocketAddr]) -> AddTorrent<'a> {
        let storage: Arc<dyn StoragePort> = self.watched.clone();
        AddTorrent {
            metainfo: &self.torrent,
            is_discovery_allowed: self.is_discovery_allowed,
            parts: &self.parts,
            priorities: &self.priorities,
            have: &self.have,
            peers,
            storage,
        }
    }

    /// Adds the torrent to `session`.
    pub async fn add(&self, session: &Session, peers: &[SocketAddr]) -> TorrentId {
        let added = session.add(self.request(peers)).await;
        added.expect("the torrent is added")
    }
}

/// A full seeder and an empty leecher that was given the seeder's address.
pub struct Transfer {
    pub seeder: Session,
    pub leecher: Session,
    pub seeding: Side,
    pub leeching: Side,
    /// The torrent in the leecher.
    pub id: TorrentId,
    /// The torrent in the seeder.
    pub seeded: TorrentId,
    /// Both sessions' clock, which stands until the test moves it.
    pub clock: Arc<ManualClock>,
}

impl Transfer {
    /// Starts it; `prepare` sees the leecher's side before it joins.
    pub async fn start(version: Version, prepare: impl FnOnce(&Side)) -> Self {
        let seeding = Side::new(torrent(version), "/seed", true).await;
        let leeching = Side::new(torrent(version), "/leech", false).await;
        prepare(&leeching);
        Self::join(seeding, leeching, &Settings::loopback()).await
    }

    /// Starts `seeding` in a seeder and `leeching` in a leecher with
    /// `settings`, given the seeder's address.
    pub async fn join(seeding: Side, leeching: Side, settings: &Settings) -> Self {
        let clock = manual_clock();
        let seeder = Session::start(&Settings::loopback(), clock.clone())
            .await
            .expect("starts");
        let leecher = Session::start(settings, clock.clone()).await.expect("starts");
        let seeded = seeding.add(&seeder, &[]).await;
        let port = seeder.listen_port().await.expect("listens");
        let id = leeching
            .add(&leecher, &[SocketAddr::from(([127, 0, 0, 1], port))])
            .await;
        Self {
            seeder,
            leecher,
            seeding,
            leeching,
            id,
            seeded,
            clock,
        }
    }

    /// Waits for the leecher's first finished piece.
    pub async fn first_piece(&self) {
        let id = self.id;
        until(&self.leecher, "finished piece", |alert| match alert {
            Alert::PieceFinished(torrent, _) if *torrent == id => Some(()),
            _ => None,
        })
        .await;
    }

    /// Holds the leecher's writes, and waits until one is waiting.
    pub async fn hold_a_write(&self) {
        let watched = &self.leeching.watched;
        watched.hold();
        let mut ticks = 0;
        while watched.waiting() == 0 {
            for alert in self.leecher.alerts().await {
                if alert == Alert::Tick {
                    tick(&mut ticks, "held write");
                }
            }
        }
    }

    /// Waits until every piece has finished in the leecher; a piece that
    /// hashes wrong, a torrent that stops on either side, or a transfer
    /// that stalls fails the test.
    pub async fn finish(&self) {
        let mut finished = PieceSet::empty(self.leeching.pieces());
        let mut ticks = 0;
        while !finished.is_full() {
            let (alerts, is_leecher) = tokio::select! {
                alerts = self.leecher.alerts() => (alerts, true),
                alerts = self.seeder.alerts() => (alerts, false),
            };
            for alert in alerts {
                match alert {
                    Alert::PieceFinished(torrent, piece) if is_leecher && torrent == self.id => {
                        finished.insert(piece);
                    }
                    Alert::Tick if is_leecher => tick(&mut ticks, "transfer"),
                    Alert::HashFailed(_, piece) => panic!("piece {piece} hashed wrong"),
                    Alert::Error(_, message) => panic!("a torrent stopped: {message}"),
                    _ => {}
                }
            }
        }
    }

    /// Ends both sessions, returning each side's storage.
    pub async fn end(self) -> (Side, Side) {
        self.leecher.shutdown().await;
        self.seeder.shutdown().await;
        (self.seeding, self.leeching)
    }
}
