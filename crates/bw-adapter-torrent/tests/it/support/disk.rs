//! A torrent's disk worker over the testkit's memory storage, fed jobs
//! the way libtorrent sends them, and what its pieces should hold.

use std::path::PathBuf;
use std::sync::Arc;

use bw_adapter_torrent::disk::{self, Completions, DiskDone, DiskJob, DiskQueue, Layout, Target};
use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StoragePort};
use bw_core::torrent::Metainfo;
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;
use tokio::sync::mpsc;

pub const PIECE: u64 = 16 * 1024;
pub const BLOCK: usize = 16 * 1024;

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

pub struct Recorder(mpsc::UnboundedSender<DiskDone>);

impl Completions for Recorder {
    fn complete(&self, done: DiskDone) {
        self.0.send(done).expect("the test keeps listening");
    }
}

pub struct Disk {
    pub torrent: Metainfo,
    pub storage: Arc<MemoryStorage>,
    pub targets: Vec<Target>,
    pub queue: DiskQueue,
    pub done: mpsc::UnboundedReceiver<DiskDone>,
    next_id: u64,
}

/// A part for every written file, unless `skipped` names it.
pub async fn disk(version: Version, skipped: Option<usize>) -> Disk {
    let torrent = torrent(version);
    let folder = PathBuf::from("/swarm");
    let storage = Arc::new(MemoryStorage::default().with_folder(&folder));
    let mut targets = Vec::new();
    for (index, file) in torrent.files().iter().enumerate() {
        if !file.is_written() || skipped == Some(index) {
            targets.push(Target::Absent);
            continue;
        }
        let target = TargetPath::new(folder.join(file.path.join("_"))).expect("absolute");
        let part = storage.prepare(&target, Some(file.size), Preallocate::None).await;
        targets.push(Target::Part {
            part: part.expect("prepare"),
            offset: 0,
        });
    }
    let layout = Layout::of_torrent(&torrent, &targets).expect("a target per file");
    let (sender, done) = mpsc::unbounded_channel();
    let completions = Arc::new(Recorder(sender));
    let shared: Arc<dyn StoragePort> = storage.clone();
    let (queue, worker) = disk::worker(layout, shared, completions);
    tokio::spawn(worker);
    Disk {
        torrent,
        storage,
        targets,
        queue,
        done,
        next_id: 0,
    }
}

impl Disk {
    pub async fn run(&mut self, job: impl FnOnce(u64) -> DiskJob) -> DiskDone {
        self.next_id += 1;
        assert!(self.queue.submit(job(self.next_id)), "the worker stopped");
        self.done.recv().await.expect("a completion")
    }

    /// Writes every written file's bytes in 16 KiB blocks of each piece, as
    /// peers deliver them.
    pub async fn write_all(&mut self) {
        let [first, second] = contents();
        let files = [first, second];
        let written = self.torrent.files().iter().filter(|file| file.is_written());
        let spans: Vec<(u64, Vec<u8>)> = written
            .zip(files)
            .map(|(file, data)| (file.offset, data))
            .collect();
        for (offset, data) in spans {
            for (index, block) in data.chunks(BLOCK).enumerate() {
                let at = offset + (index * BLOCK) as u64;
                let piece = u32::try_from(at / PIECE).expect("small");
                let within = u32::try_from(at % PIECE).expect("small");
                let data = Bytes::copy_from_slice(block);
                let done = self
                    .run(|id| DiskJob::Write {
                        id,
                        piece,
                        offset: within,
                        data,
                    })
                    .await;
                assert!(matches!(done, DiskDone::Write { result: Ok(()), .. }), "{done:?}");
            }
        }
    }

    pub async fn hash(&mut self, piece: u32, is_v1: bool, v2_blocks: u32) -> disk::PieceHashes {
        let done = self
            .run(|id| DiskJob::Hash {
                id,
                piece,
                is_v1,
                v2_blocks,
            })
            .await;
        let DiskDone::Hash { result, .. } = done else {
            panic!("{done:?}");
        };
        result.expect("hash")
    }
}

/// The torrent's v1 piece space: the files back to back, padding as zeros.
pub fn v1_space(torrent: &Metainfo) -> Vec<u8> {
    let mut space = Vec::new();
    let mut data = contents().into_iter();
    for file in torrent.files() {
        match file.is_written() {
            true => space.extend(data.next().expect("a written file")),
            false => space.resize(space.len() + file.size as usize, 0),
        }
    }
    space
}

/// How many writes `write_all` makes: one per 16 KiB block of each file.
pub fn disk_writes() -> u64 {
    contents()
        .iter()
        .map(|data| data.len().div_ceil(BLOCK) as u64)
        .sum()
}
