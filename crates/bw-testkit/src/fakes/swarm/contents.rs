//! What a seeded torrent's files hold, checked against the torrent's own
//! hashes, so a fixture with the wrong contents fails where it is seeded,
//! as it would against a real swarm.

use bw_core::torrent::merkle::{Node, block_hash, layer_of_blocks, root_of_blocks, root_of_layer};
use bw_core::torrent::{Metainfo, TorrentFile};
use sha1::{Digest, Sha1};

const BLOCK: usize = 16 * 1024;

/// Each file's bytes, in the torrent's order; empty for a file that is not
/// written. Panics when the contents do not fit the files or their hashes.
pub(super) fn files_of(torrent: &Metainfo, contents: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut contents = contents.iter();
    let files: Vec<Vec<u8>> = torrent
        .files()
        .iter()
        .map(|file| {
            if !file.is_written() {
                return Vec::new();
            }
            let content = contents.next().expect("contents for every written file");
            assert_eq!(
                content.len() as u64,
                file.size,
                "contents fit the torrent's files"
            );
            content.clone()
        })
        .collect();
    check_v1(torrent, &files);
    for (index, (file, content)) in torrent.files().iter().zip(&files).enumerate() {
        check_v2(torrent, file, content, index);
    }
    files
}

fn check_v1(torrent: &Metainfo, files: &[Vec<u8>]) {
    let Some(hashes) = torrent.v1_piece_hashes() else {
        return;
    };
    for (piece, expected) in hashes.chunks(20).enumerate() {
        let piece = piece as u64;
        let start = piece * torrent.piece_length();
        let mut bytes = vec![0; to_index(torrent.piece_size(piece))];
        for span in torrent.spans_of_piece(piece) {
            let at = to_index(torrent.files()[span.file].offset + span.range.start - start);
            let range = to_index(span.range.start)..to_index(span.range.end);
            bytes[at..at + range.len()].copy_from_slice(&files[span.file][range]);
        }
        let found: [u8; 20] = Sha1::digest(&bytes).into();
        assert_eq!(
            found.as_slice(),
            expected,
            "seeded contents do not hash to piece {piece}"
        );
    }
}

fn check_v2(torrent: &Metainfo, file: &TorrentFile, content: &[u8], index: usize) {
    let Some(expected) = file.pieces_root else {
        return;
    };
    let blocks: Vec<Node> = content.chunks(BLOCK).map(block_hash).collect();
    let piece_length = torrent.piece_length();
    let found = if content.len() as u64 <= piece_length {
        root_of_blocks(&blocks)
    } else {
        root_of_layer(&layer_of_blocks(&blocks, piece_length), piece_length)
    };
    assert_eq!(
        found,
        Some(expected),
        "seeded contents do not hash to file {index}'s root"
    );
}

fn to_index(offset: u64) -> usize {
    usize::try_from(offset).expect("in-memory offsets fit in usize")
}
