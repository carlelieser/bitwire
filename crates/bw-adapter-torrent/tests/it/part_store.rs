//! A skipped file's bytes in a piece it shares with a selected file go to
//! the job's part store, so the piece is whole on disk: it hashes right,
//! it can be read back for a peer, and the file selected later takes its
//! edge bytes from the store and ends byte for byte as the torrent has it.

use std::path::PathBuf;
use std::sync::Arc;

use bw_adapter_torrent::disk::{self, Completions, DiskDone, DiskJob, DiskQueue, Layout};
use bw_core::path::{PartHandle, TargetPath};
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bw_core::torrent::{Metainfo, PartStoreLayout};
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;
use sha1::{Digest as _, Sha1};
use tokio::sync::mpsc;

const PIECE: u64 = 16 * 1024;

/// Two files that share piece 2: the first ends 7,232 bytes into it.
fn contents() -> [Vec<u8>; 2] {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    [first, second]
}

fn torrent() -> Metainfo {
    let [first, second] = contents();
    let bytes = TorrentBuilder::new("t", Version::V1)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
        .build();
    Metainfo::parse(&bytes).expect("the test torrent parses")
}

/// The files back to back: what each piece holds.
fn space() -> Vec<u8> {
    contents().concat()
}

struct Recorder(mpsc::UnboundedSender<DiskDone>);

impl Completions for Recorder {
    fn complete(&self, done: DiskDone) {
        self.0.send(done).expect("the test keeps listening");
    }
}

struct Job {
    torrent: Metainfo,
    storage: Arc<MemoryStorage>,
    store: PartHandle,
}

impl Job {
    async fn new() -> Self {
        let storage = Arc::new(MemoryStorage::default().with_folder("/swarm"));
        let mut job = Self {
            torrent: torrent(),
            storage,
            store: PartHandle::from_raw(0),
        };
        job.store = job.prepare("store", 0).await;
        job
    }

    async fn prepare(&self, name: &str, size: u64) -> PartHandle {
        let target = TargetPath::new(PathBuf::from("/swarm").join(name)).expect("absolute");
        let prepared = self.storage.prepare(&target, Some(size), Preallocate::None);
        prepared.await.expect("prepare")
    }

    /// A worker writing into `parts` and the store, run beside the test.
    fn disk(&self, parts: &[Option<PartHandle>]) -> Disk {
        let layout = Layout::of_job(&self.torrent, parts, Some(self.store)).expect("a part per file");
        let (sender, done) = mpsc::unbounded_channel();
        let storage: Arc<dyn StoragePort> = self.storage.clone();
        let (queue, worker) = disk::worker(layout, storage, Arc::new(Recorder(sender)));
        tokio::spawn(worker);
        Disk {
            queue,
            done,
            next_id: 0,
        }
    }

    /// What the core does when the skipped file `file` is selected: its
    /// part, with the store's bytes for the verified pieces moved in.
    async fn select(&self, file: usize) -> PartHandle {
        let part = self.prepare("a", self.torrent.files()[file].size).await;
        for span in PartStoreLayout::of(&self.torrent).spans_of_file(&self.torrent, file) {
            let bytes = self.storage.read_at(&self.store, span.store).await.expect("read the store");
            let written = self.storage.write_at(&part, span.file.start, bytes).await;
            written.expect("write the file");
        }
        part
    }
}

struct Disk {
    queue: DiskQueue,
    done: mpsc::UnboundedReceiver<DiskDone>,
    next_id: u64,
}

impl Disk {
    async fn run(&mut self, job: impl FnOnce(u64) -> DiskJob) -> DiskDone {
        self.next_id += 1;
        assert!(self.queue.submit(job(self.next_id)), "the worker stopped");
        self.done.recv().await.expect("a completion")
    }

    /// Writes `piece` as a peer delivers it, in one block.
    async fn write_piece(&mut self, piece: u32) -> DiskDone {
        let start = usize::try_from(u64::from(piece) * PIECE).expect("small");
        let space = space();
        let data = Bytes::copy_from_slice(&space[start..space.len().min(start + PIECE as usize)]);
        self.run(|id| DiskJob::Write {
            id,
            piece,
            offset: 0,
            data,
        })
        .await
    }

    async fn read_piece(&mut self, piece: u32) -> Bytes {
        let done = self
            .run(|id| DiskJob::Read {
                id,
                piece,
                offset: 0,
                len: PIECE as u32,
            })
            .await;
        let DiskDone::Read { result, .. } = done else {
            panic!("{done:?}");
        };
        result.expect("read")
    }
}

fn is_written(done: &DiskDone) -> bool {
    matches!(done, DiskDone::Write { result: Ok(()), .. })
}

#[tokio::test]
async fn a_shared_piece_is_whole_on_disk_and_can_be_served() {
    let job = Job::new().await;
    let second = job.prepare("b", 20_000).await;
    let mut disk = job.disk(&[None, Some(second)]);

    let done = disk.write_piece(2).await;
    assert!(is_written(&done), "{done:?}");
    let hashed = disk
        .run(|id| DiskJob::Hash {
            id,
            piece: 2,
            is_v1: true,
            v2_blocks: 0,
        })
        .await;

    let piece = &space()[2 * PIECE as usize..3 * PIECE as usize];
    let DiskDone::Hash { result, .. } = hashed else {
        panic!("{hashed:?}");
    };
    let expected: [u8; 20] = Sha1::digest(piece).into();
    assert_eq!(result.expect("hash").v1, Some(expected));
    assert_eq!(disk.read_piece(2).await.as_ref(), piece, "the piece a peer is served");
    let store = job.storage.read_at(&job.store, 0..PIECE).await.expect("the store");
    assert_eq!(&store[..7_232], &piece[..7_232], "the skipped file's edge bytes");
}

#[tokio::test]
async fn bytes_of_a_skipped_file_in_no_shared_piece_are_refused() {
    let job = Job::new().await;
    let second = job.prepare("b", 20_000).await;
    let mut disk = job.disk(&[None, Some(second)]);

    let done = disk.write_piece(1).await;

    let DiskDone::Write { result, .. } = done else {
        panic!("{done:?}");
    };
    assert_eq!(result.expect_err("refused").kind, StorageErrorKind::UnknownPart);
}

#[tokio::test]
async fn a_file_selected_after_its_shared_piece_ends_byte_exact() {
    let job = Job::new().await;
    let second = job.prepare("b", 20_000).await;
    let mut skipping = job.disk(&[None, Some(second)]);
    for piece in [2, 3] {
        assert!(is_written(&skipping.write_piece(piece).await));
    }

    let first = job.select(0).await;
    let mut selected = job.disk(&[Some(first), Some(second)]);
    for piece in [0, 1] {
        assert!(is_written(&selected.write_piece(piece).await));
    }

    let [expected, _] = contents();
    let read = job.storage.read_at(&first, 0..40_000).await.expect("the file");
    assert_eq!(read.as_ref(), expected.as_slice(), "the selected file");
}
