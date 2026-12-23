//! libtorrent's disk jobs go through the core's storage: written into the
//! parts at the torrent's file offsets, read back, and hashed as v1 and v2
//! check pieces; padding is zeros, a file without a part is refused, and a
//! full disk is the storage's own error.

use std::path::PathBuf;
use std::sync::Arc;

use bw_adapter_torrent::disk::{self, Completions, DiskDone, DiskJob, DiskQueue, Layout, Target};
use bw_core::path::TargetPath;
use bw_core::ports::{Preallocate, StorageErrorKind, StoragePort};
use bw_core::torrent::{Metainfo, merkle};
use bw_testkit::fakes::MemoryStorage;
use bw_testkit::torrent::{TorrentBuilder, Version};
use bytes::Bytes;
use sha1::{Digest as _, Sha1};
use tokio::sync::mpsc;

const PIECE: u64 = 16 * 1024;
const BLOCK: usize = 16 * 1024;

fn contents() -> [Vec<u8>; 2] {
    let first = (0..40_000_u32).map(|index| (index % 251) as u8).collect();
    let second = (0..20_000_u32).map(|index| (index % 13) as u8).collect();
    [first, second]
}

fn torrent(version: Version) -> Metainfo {
    let [first, second] = contents();
    let bytes = TorrentBuilder::new("t", version)
        .piece_length(PIECE)
        .file(&["a"], first)
        .file(&["b"], second)
        .build();
    Metainfo::parse(&bytes).expect("the test torrent parses")
}

struct Recorder(mpsc::UnboundedSender<DiskDone>);

impl Completions for Recorder {
    fn complete(&self, done: DiskDone) {
        self.0.send(done).expect("the test keeps listening");
    }
}

struct Disk {
    torrent: Metainfo,
    storage: Arc<MemoryStorage>,
    targets: Vec<Target>,
    queue: DiskQueue,
    done: mpsc::UnboundedReceiver<DiskDone>,
    next_id: u64,
}

/// A part for every written file, unless `skipped` names it.
async fn disk(version: Version, skipped: Option<usize>) -> Disk {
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
    let (queue, _) = disk::spawn(layout, shared, completions, &tokio::runtime::Handle::current());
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
    async fn run(&mut self, job: impl FnOnce(u64) -> DiskJob) -> DiskDone {
        self.next_id += 1;
        assert!(self.queue.submit(job(self.next_id)), "the worker stopped");
        self.done.recv().await.expect("a completion")
    }

    /// Writes every written file's bytes in 16 KiB blocks of each piece, as
    /// peers deliver them.
    async fn write_all(&mut self) {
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

    async fn hash(&mut self, piece: u32, is_v1: bool, v2_blocks: u32) -> disk::PieceHashes {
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
fn v1_space(torrent: &Metainfo) -> Vec<u8> {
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

#[tokio::test]
async fn writes_land_in_the_parts_at_their_file_offsets() {
    let mut disk = disk(Version::Hybrid, None).await;

    disk.write_all().await;

    let written = disk.targets.iter().filter_map(|target| match target {
        Target::Part { part, .. } => Some(*part),
        _ => None,
    });
    for (part, content) in written.zip(contents()) {
        let read = disk.storage.read_at(&part, 0..content.len() as u64).await;
        assert_eq!(read.expect("read_at").as_ref(), content.as_slice());
    }
}

#[tokio::test]
async fn v1_pieces_hash_over_the_files_and_their_padding() {
    for version in [Version::V1, Version::Hybrid] {
        let mut disk = disk(version, None).await;
        disk.write_all().await;
        let space = v1_space(&disk.torrent);

        for (piece, expected) in space.chunks(PIECE as usize).enumerate() {
            let hashes = disk.hash(piece as u32, true, 0).await;

            let expected: [u8; 20] = Sha1::digest(expected).into();
            assert_eq!(hashes.v1, Some(expected), "{version:?} piece {piece}");
            assert!(hashes.v2.is_empty(), "v2 hashes nobody asked for");
        }
    }
}

#[tokio::test]
async fn v2_block_hashes_make_each_file_root() {
    for version in [Version::V2, Version::Hybrid] {
        let mut disk = disk(version, None).await;
        disk.write_all().await;
        let files = disk.torrent.files().to_vec();

        for file in files.iter().filter(|file| file.pieces_root.is_some()) {
            let mut blocks = Vec::new();
            for piece in disk
                .torrent
                .pieces_of_file(files.iter().position(|f| f == file).expect("listed"))
            {
                let blocks_in_piece = (PIECE as usize / BLOCK) as u32;
                let hashes = disk.hash(piece as u32, false, blocks_in_piece).await;
                assert_eq!(hashes.v1, None, "v1 hash nobody asked for");
                blocks.extend(hashes.v2);
            }

            let layer = merkle::layer_of_blocks(&blocks, PIECE);
            let root = merkle::root_of_layer(&layer, PIECE);
            assert_eq!(root, file.pieces_root, "{version:?} {:?}", file.path);
        }
    }
}

#[tokio::test]
async fn a_block_hash_is_of_that_block_only() {
    let mut disk = disk(Version::V2, None).await;
    disk.write_all().await;
    // The second file starts on piece 3; its data is 20,000 bytes.
    let [_, second] = contents();

    let done = disk
        .run(|id| DiskJob::BlockHash {
            id,
            piece: 4,
            offset: 0,
        })
        .await;

    let tail = &second[PIECE as usize..];
    assert_eq!(
        done,
        DiskDone::BlockHash {
            id: 1 + disk_writes(),
            result: Ok(merkle::block_hash(tail)),
        }
    );
}

/// How many writes `write_all` makes: one per 16 KiB block of each file.
fn disk_writes() -> u64 {
    contents()
        .iter()
        .map(|data| data.len().div_ceil(BLOCK) as u64)
        .sum()
}

#[tokio::test]
async fn padding_reads_as_zeros() {
    let mut disk = disk(Version::Hybrid, None).await;
    disk.write_all().await;
    let space = v1_space(&disk.torrent);

    let done = disk
        .run(|id| DiskJob::Read {
            id,
            piece: 2,
            offset: 0,
            len: PIECE as u32,
        })
        .await;

    let DiskDone::Read { result, .. } = done else {
        panic!("{done:?}");
    };
    let piece = &space[2 * PIECE as usize..3 * PIECE as usize];
    assert_eq!(result.expect("read").as_ref(), piece);
    assert!(piece.ends_with(&[0; 100]), "piece 2 ends in padding");
}

#[tokio::test]
async fn a_file_without_a_part_is_never_written() {
    let mut disk = disk(Version::V1, Some(1)).await;

    let done = disk
        .run(|id| DiskJob::Write {
            id,
            piece: 3,
            offset: 0,
            data: Bytes::from(vec![1; 4096]),
        })
        .await;

    let DiskDone::Write { result, .. } = done else {
        panic!("{done:?}");
    };
    assert_eq!(result.expect_err("refused").kind, StorageErrorKind::UnknownPart);
}

#[tokio::test]
async fn a_full_disk_fails_the_write_with_no_space() {
    let mut disk = disk(Version::V1, None).await;
    disk.storage.fill_disk();

    let done = disk
        .run(|id| DiskJob::Write {
            id,
            piece: 0,
            offset: 0,
            data: Bytes::from(vec![1; BLOCK]),
        })
        .await;

    let DiskDone::Write { result, .. } = done else {
        panic!("{done:?}");
    };
    assert_eq!(result.expect_err("refused").kind, StorageErrorKind::NoSpace);
}

#[tokio::test]
async fn jobs_complete_in_the_order_they_came() {
    let mut disk = disk(Version::V1, None).await;
    let block = Bytes::from(vec![7; BLOCK]);

    for id in 1..=3 {
        let job = match id {
            2 => DiskJob::Fence {
                id,
                is_flushing: true,
            },
            _ => DiskJob::Write {
                id,
                piece: 0,
                offset: 0,
                data: block.clone(),
            },
        };
        assert!(disk.queue.submit(job));
    }

    let mut order = Vec::new();
    for _ in 0..3 {
        order.push(match disk.done.recv().await.expect("a completion") {
            DiskDone::Write { id, .. } | DiskDone::Fence { id } => id,
            other => panic!("{other:?}"),
        });
    }
    assert_eq!(order, [1, 2, 3]);
}
