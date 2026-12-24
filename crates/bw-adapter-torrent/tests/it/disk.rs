//! libtorrent's disk jobs go through the core's storage: written into the
//! parts at the torrent's file offsets, read back, and hashed as v1 and v2
//! check pieces; padding is zeros, a file without a part is refused, and a
//! full disk is the storage's own error.

use bw_adapter_torrent::disk::{DiskDone, DiskJob, Target};
use bw_core::ports::{StorageErrorKind, StoragePort as _};
use bw_core::torrent::merkle;
use bw_testkit::torrent::Version;
use bytes::Bytes;
use sha1::{Digest as _, Sha1};

use crate::support::disk::{BLOCK, PIECE, contents, disk, disk_writes, v1_space};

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
            assert_eq!(root, file.pieces_root, "{version:?} {:?}", file.place);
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
            id: 1 + disk_writes(&disk.torrent),
            result: Ok(merkle::block_hash(tail)),
        }
    );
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
            DiskDone::Write { id, .. } | DiskDone::Fence { id, .. } => id,
            other => panic!("{other:?}"),
        });
    }
    assert_eq!(order, [1, 2, 3]);
}

#[tokio::test]
async fn a_flush_that_fails_fails_its_fence() {
    let mut disk = disk(Version::V1, None).await;
    let Target::Part { part, .. } = disk.targets[0] else {
        panic!("the first file has a part");
    };
    disk.storage.discard(part).await.expect("discarded");

    let done = disk
        .run(|id| DiskJob::Fence {
            id,
            is_flushing: true,
        })
        .await;

    let DiskDone::Fence { result, .. } = done else {
        panic!("{done:?}");
    };
    assert_eq!(
        result.expect_err("the flush failed").kind,
        StorageErrorKind::UnknownPart
    );
}

#[tokio::test]
async fn bytes_past_their_piece_are_refused() {
    let mut disk = disk(Version::V1, None).await;
    disk.write_all().await;

    let done = disk
        .run(|id| DiskJob::Read {
            id,
            piece: 0,
            offset: u32::try_from(PIECE).expect("small"),
            len: 16,
        })
        .await;

    let DiskDone::Read { result, .. } = done else {
        panic!("{done:?}");
    };
    result.expect_err("a read past the piece is refused");
}
