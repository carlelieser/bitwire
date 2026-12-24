//! Torrents of each version parse to their info hashes, files, and piece
//! layout; torrents that break BEP 3 or BEP 52 are refused with the reason.

use bw_core::torrent::{FileSpan, Metainfo, MetainfoErrorKind, TorrentVersion, limits};
use bw_testkit::torrent::{Bencode, TorrentBuilder, Version};

const PIECE: u64 = 16 * 1024;

fn bytes(length: usize, seed: u8) -> Vec<u8> {
    (0..length)
        .map(|index| (index as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn two_files(version: Version) -> TorrentBuilder {
    TorrentBuilder::new("album", version)
        .file(&["a.flac"], bytes(40_000, 1))
        .file(&["covers", "b.jpg"], bytes(5_000, 2))
}

fn refusal(torrent: &[u8]) -> MetainfoErrorKind {
    Metainfo::parse(torrent).expect_err("refused").kind
}

/// The paths of the files that are written, below the job's folder.
fn written_paths(torrent: &Metainfo) -> Vec<String> {
    (0..torrent.files().len())
        .filter(|&file| torrent.files()[file].is_written())
        .map(|file| torrent.path(file).join("/"))
        .collect()
}

#[test]
fn a_v1_torrent_is_named_by_the_sha1_of_its_info_dictionary() {
    let builder = two_files(Version::V1);
    let torrent = Metainfo::parse(&builder.build()).expect("parses");
    let (sha1, _) = builder.info_hashes();
    assert_eq!(torrent.version(), TorrentVersion::V1);
    assert_eq!(torrent.info_hashes().v1(), Some(sha1));
    assert_eq!(torrent.info_hashes().v2(), None);
    assert_eq!(written_paths(&torrent), ["album/a.flac", "album/covers/b.jpg"]);
    assert_eq!(torrent.total_size(), 45_000);
    assert_eq!(torrent.piece_count(), 45_000_u64.div_ceil(PIECE));
}

#[test]
fn a_v2_torrent_starts_each_file_on_a_piece_and_checks_its_layers() {
    let builder = two_files(Version::V2);
    let torrent = Metainfo::parse(&builder.build()).expect("parses");
    let (_, sha256) = builder.info_hashes();
    assert_eq!(torrent.version(), TorrentVersion::V2);
    assert_eq!(torrent.info_hashes().v2(), Some(sha256));
    let offsets: Vec<_> = torrent.files().iter().map(|file| file.offset).collect();
    assert_eq!(offsets, [0, 3 * PIECE]);
    assert_eq!(torrent.piece_count(), 4);
    assert!(torrent.files().iter().all(|file| file.pieces_root.is_some()));
}

#[test]
fn a_hybrid_torrent_has_both_hashes_and_never_writes_its_padding() {
    let builder = two_files(Version::Hybrid);
    let torrent = Metainfo::parse(&builder.build()).expect("parses");
    let (sha1, sha256) = builder.info_hashes();
    assert_eq!(torrent.version(), TorrentVersion::Hybrid);
    assert_eq!(torrent.info_hashes().v1(), Some(sha1));
    assert_eq!(torrent.info_hashes().v2(), Some(sha256));
    let written: Vec<_> = torrent.files().iter().filter(|file| file.is_written()).collect();
    assert_eq!(torrent.files().len(), 3, "a padding file between the two");
    assert_eq!(written.len(), 2);
    assert!(torrent.files()[1].place.is_none());
    assert!(torrent.path(1).is_empty());
    assert_eq!(written[1].offset, 3 * PIECE);
    assert!(written.iter().all(|file| file.pieces_root.is_some()));
}

#[test]
fn a_single_file_torrent_is_its_name_in_every_version() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let builder = TorrentBuilder::new("disk.iso", version).single(bytes(70_000, 3));
        let torrent = Metainfo::parse(&builder.build()).expect("parses");
        assert_eq!(written_paths(&torrent), ["disk.iso"], "{version:?}");
    }
}

#[test]
fn every_version_lays_its_paths_out_inside_the_torrents_folder() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let builder = TorrentBuilder::new("t", version)
            .file(&["..", "x"], vec![1])
            .file(&["X"], vec![2]);
        let torrent = Metainfo::parse(&builder.build()).expect("parses");
        assert_eq!(written_paths(&torrent), ["t/x", "t/X (1)"], "{version:?}");
    }
}

#[test]
fn a_path_of_nothing_but_dots_is_refused() {
    let builder = TorrentBuilder::new("t", Version::V1).file(&["..", "."], vec![1]);
    let error = Metainfo::parse(&builder.build()).expect_err("refused");
    assert_eq!((error.kind, error.file), (MetainfoErrorKind::EmptyPath, Some(0)));
}

#[test]
fn a_path_deeper_than_the_bound_is_refused() {
    let deep: Vec<&str> = std::iter::repeat_n("d", 66).collect();
    let builder = TorrentBuilder::new("t", Version::V1).file(&deep, vec![1]);
    assert_eq!(refusal(&builder.build()), MetainfoErrorKind::PathTooDeep);
}

#[test]
fn pieces_map_onto_the_bytes_of_the_files_they_hold() {
    let torrent = Metainfo::parse(&two_files(Version::V1).build()).expect("parses");
    assert_eq!(
        torrent.spans_of_piece(2),
        [
            FileSpan {
                file: 0,
                range: 2 * PIECE..40_000
            },
            FileSpan {
                file: 1,
                range: 0..5_000
            },
        ]
    );
    assert_eq!(torrent.pieces_of_file(1), 2..3);
    assert_eq!(torrent.piece_size(2), 45_000 - 2 * PIECE);
    assert!(torrent.spans_of_piece(3).is_empty());
    let exact = TorrentBuilder::new("x", Version::V1).single(bytes(2 * PIECE as usize, 4));
    let exact = Metainfo::parse(&exact.build()).expect("parses");
    assert_eq!(exact.pieces_of_file(0), 0..2, "a file ending on a piece boundary");
}

#[test]
fn a_private_torrent_keeps_only_tracker_urls_it_can_use() {
    let builder = two_files(Version::V1)
        .private()
        .tracker("udp://tracker.example:6969/announce")
        .tracker("wss://tracker.example/")
        .tracker("https://tracker.example/announce")
        .tracker("https://tracker.example/announce")
        .tracker("https://user:secret@tracker.example/announce");
    let (torrent, sources) = Metainfo::parse_with_sources(&builder.build()).expect("parses");
    assert!(torrent.is_private());
    let tiers = sources.trackers.tiers();
    assert_eq!(
        tiers,
        [vec![
            "udp://tracker.example:6969/announce".to_owned(),
            "https://tracker.example/announce".to_owned()
        ]]
    );
}

fn with_info(builder: &TorrentBuilder, change: impl FnOnce(&mut Bencode)) -> Vec<u8> {
    let mut root = builder.root();
    change(root.entry("info").expect("info"));
    root.encode()
}

#[test]
fn refuses_torrents_that_break_their_own_rules() {
    let v1 = two_files(Version::V1);
    let not_a_power = with_info(&v1, |info| info.insert("piece length", Bencode::Integer(20_000)));
    assert_eq!(refusal(&not_a_power), MetainfoErrorKind::InvalidPieceLength);
    let short_pieces = with_info(&v1, |info| info.insert("pieces", Bencode::Bytes(vec![0; 20])));
    assert_eq!(refusal(&short_pieces), MetainfoErrorKind::InvalidPieces);
    for nothing in ["..", "...", "\u{202E}", "\u{200B}"] {
        let no_name = with_info(&v1, |info| info.insert("name", Bencode::text(nothing)));
        assert_eq!(refusal(&no_name), MetainfoErrorKind::MissingName, "{nothing:?}");
    }
    let v3 = with_info(&two_files(Version::V2), |info| {
        info.insert("meta version", Bencode::Integer(3))
    });
    assert_eq!(refusal(&v3), MetainfoErrorKind::UnsupportedVersion);
    assert_eq!(refusal(b"le"), MetainfoErrorKind::NotADictionary);
    assert_eq!(refusal(b"de"), MetainfoErrorKind::MissingInfo);
}

#[test]
fn refuses_a_piece_layer_that_does_not_hash_to_its_root() {
    let builder = two_files(Version::V2);
    let mut root = builder.root();
    let Some(Bencode::Dict(layers)) = root.entry("piece layers") else {
        panic!("piece layers");
    };
    let layer = layers.values_mut().next().expect("one layer");
    let Bencode::Bytes(layer) = layer else {
        panic!("bytes")
    };
    layer[0] ^= 1;
    let error = Metainfo::parse(&root.encode()).expect_err("refused");
    assert_eq!(
        (error.kind, error.file),
        (MetainfoErrorKind::InvalidPieceLayers, Some(0))
    );
}

#[test]
fn refuses_a_hybrid_whose_two_file_lists_disagree() {
    let builder = two_files(Version::Hybrid);
    let changed = with_info(&builder, |info| {
        let Some(Bencode::List(files)) = info.entry("files") else {
            panic!("files")
        };
        files[0].insert("length", Bencode::Integer(39_999));
        files[1].insert("length", Bencode::Integer(9_153));
    });
    assert_eq!(refusal(&changed), MetainfoErrorKind::HybridMismatch);
}

#[test]
fn refuses_sizes_past_what_a_file_system_holds() {
    let builder = TorrentBuilder::new("big", Version::V1)
        .file(&["a"], Vec::new())
        .file(&["b"], Vec::new());
    let changed = with_info(&builder, |info| {
        let Some(Bencode::List(files)) = info.entry("files") else {
            panic!("files")
        };
        files
            .iter_mut()
            .for_each(|file| file.insert("length", Bencode::Integer(i64::MAX)));
    });
    assert_eq!(refusal(&changed), MetainfoErrorKind::SizeOverflow);
}

#[test]
fn refuses_input_past_the_size_bound_before_reading_it() {
    let oversized = vec![b'd'; limits::MAX_METAINFO_BYTES + 1];
    assert_eq!(refusal(&oversized), MetainfoErrorKind::TooLarge);
}

#[test]
fn reads_an_info_dictionary_sent_for_a_magnet_link() {
    let builder = two_files(Version::Hybrid);
    let info = Bencode::Dict(Default::default());
    let mut root = builder.root();
    let info_bytes = std::mem::replace(root.entry("info").expect("info"), info).encode();
    let torrent = Metainfo::from_stored_info(&info_bytes).expect("parses");
    let (sha1, sha256) = builder.info_hashes();
    assert_eq!(torrent.info_hashes().v1(), Some(sha1));
    assert_eq!(torrent.info_hashes().v2(), Some(sha256));
    assert_eq!(torrent.info_bytes().as_ref(), info_bytes.as_slice());
}

#[test]
fn files_deep_in_one_folder_share_its_folders_in_every_version() {
    let folders: Vec<String> = (0..48).map(|depth| format!("level {depth}")).collect();
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let mut builder = TorrentBuilder::new("t", version);
        for file in 0..300 {
            let name = format!("{file}.bin");
            let path: Vec<&str> = folders
                .iter()
                .map(String::as_str)
                .chain([name.as_str()])
                .collect();
            builder = builder.file(&path, vec![1]);
        }
        let torrent = Metainfo::parse(&builder.build()).expect("parses");
        let names: Vec<&str> = torrent
            .folders()
            .as_slice()
            .iter()
            .map(|folder| folder.name.as_str())
            .collect();
        let expected: Vec<&str> = ["", "t"]
            .into_iter()
            .chain(folders.iter().map(String::as_str))
            .collect();
        assert_eq!(names, expected, "{version:?}");
        assert_eq!(torrent.path(0).len(), 50, "{version:?}");
    }
}

#[test]
fn reasons_name_the_bounds_they_hold() {
    let reasons = [
        MetainfoErrorKind::TooLarge,
        MetainfoErrorKind::PathTooDeep,
        MetainfoErrorKind::TooManyFiles,
    ]
    .map(MetainfoErrorKind::reason);
    assert_eq!(
        reasons,
        [
            "the torrent is larger than 10,000,000 bytes",
            "a file in the torrent is nested more than 64 folders deep",
            "the torrent has more than 500,000 files",
        ]
    );
}
