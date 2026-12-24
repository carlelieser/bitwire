//! Fuzz target bodies for the core's torrent parsers; each checks a
//! property of what it accepts.

use std::collections::HashSet;

use bw_core::path::NameFolding;
use bw_core::torrent::Metainfo;
use bw_core::torrent::bencode::{decode, encode};
use bw_core::torrent::limits::DECODE;

const FOLDING: NameFolding = NameFolding {
    is_case_insensitive: true,
    is_normalization_insensitive: true,
};

/// What decodes encodes back to the same bytes: no value has a second
/// spelling.
pub fn bencode(data: &[u8]) {
    if let Ok(value) = decode(data, DECODE) {
        assert_eq!(encode(&value), data, "bencode did not round-trip");
    }
}

/// A torrent that parses lays out every written file inside its folder,
/// under a name no other file shares, and its pieces cover its files.
pub fn metainfo(data: &[u8]) {
    for torrent in [Metainfo::parse(data), Metainfo::from_stored_info(data)]
        .into_iter()
        .flatten()
    {
        check_layout(&torrent);
        check_pieces(&torrent);
    }
}

fn check_layout(torrent: &Metainfo) {
    let mut seen = HashSet::new();
    let written = (0..torrent.files().len()).filter(|&file| torrent.files()[file].is_written());
    for file in written {
        let path = torrent.path(file);
        assert_eq!(path.first().copied(), Some(torrent.name()), "outside the folder");
        for part in &path {
            let is_named = !matches!(*part, "" | "." | "..");
            assert!(
                is_named && !part.contains(['/', '\\', ':']),
                "unsafe component {part:?}"
            );
        }
        let key: Vec<String> = path.iter().map(|part| FOLDING.key(part)).collect();
        assert!(seen.insert(key), "two files at {path:?}");
    }
}

fn check_pieces(torrent: &Metainfo) {
    let files = torrent.files();
    for piece in 0..torrent.piece_count().min(256) {
        for span in torrent.spans_of_piece(piece) {
            let file = &files[span.file];
            assert!(span.range.end <= file.size, "span past its file");
            assert!(
                torrent.pieces_of_file(span.file).contains(&piece),
                "piece not of its file"
            );
        }
    }
}
