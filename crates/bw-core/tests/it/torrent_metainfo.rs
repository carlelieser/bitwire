//! Torrents of each version parse to their info hashes, files, and piece
//! layout; torrents that break BEP 3 or BEP 52 are refused with the reason.

use bw_core::torrent::{FileSpan, InfoHashes, Metainfo, MetainfoErrorKind, TorrentVersion};
use sha2::{Digest as _, Sha256};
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

#[test]
fn a_v1_torrent_is_named_by_the_sha1_of_its_info_dictionary() {
    let builder = two_files(Version::V1);
    let torrent = Metainfo::parse(&builder.build()).expect("parses");
    let (sha1, _) = builder.info_hashes();
    assert_eq!(torrent.version(), TorrentVersion::V1);
    assert_eq!(torrent.info_hashes().v1(), Some(sha1));
    assert_eq!(torrent.info_hashes().v2(), None);
    let paths: Vec<_> = torrent.files().iter().map(|file| file.path.join("/")).collect();
    assert_eq!(paths, ["album/a.flac", "album/covers/b.jpg"]);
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
    assert!(torrent.files()[1].path.is_empty());
    assert_eq!(written[1].offset, 3 * PIECE);
    assert!(written.iter().all(|file| file.pieces_root.is_some()));
}

#[test]
fn a_single_file_torrent_is_its_name_in_every_version() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let builder = TorrentBuilder::new("disk.iso", version).single(bytes(70_000, 3));
        let torrent = Metainfo::parse(&builder.build()).expect("parses");
        let paths: Vec<_> = torrent.files().iter().map(|file| file.path.clone()).collect();
        assert_eq!(paths, [vec!["disk.iso".to_owned()]], "{version:?}");
    }
}

#[test]
fn every_version_lays_its_paths_out_inside_the_torrents_folder() {
    for version in [Version::V1, Version::V2, Version::Hybrid] {
        let builder = TorrentBuilder::new("t", version)
            .file(&["..", "x"], vec![1])
            .file(&["X"], vec![2]);
        let torrent = Metainfo::parse(&builder.build()).expect("parses");
        let paths: Vec<_> = torrent
            .files()
            .iter()
            .filter(|file| file.is_written())
            .map(|file| file.path.join("/"))
            .collect();
        assert_eq!(paths, ["t/x", "t/X (1)"], "{version:?}");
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
    let no_name = with_info(&v1, |info| info.insert("name", Bencode::text("..")));
    assert_eq!(refusal(&no_name), MetainfoErrorKind::MissingName);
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
    let oversized = vec![b'd'; 32 * 1024 * 1024 + 1];
    assert_eq!(refusal(&oversized), MetainfoErrorKind::TooLarge);
}

#[test]
fn reads_an_info_dictionary_sent_for_a_magnet_link() {
    let builder = two_files(Version::Hybrid);
    let info = Bencode::Dict(Default::default());
    let mut root = builder.root();
    let info_bytes = std::mem::replace(root.entry("info").expect("info"), info).encode();
    let torrent = Metainfo::from_info(&info_bytes).expect("parses");
    let (sha1, sha256) = builder.info_hashes();
    assert_eq!(torrent.info_hashes().v1(), Some(sha1));
    assert_eq!(torrent.info_hashes().v2(), Some(sha256));
    assert_eq!(torrent.info_bytes().as_ref(), info_bytes.as_slice());
}

fn info_of(builder: &TorrentBuilder) -> Vec<u8> {
    let mut root = builder.root();
    root.entry("info").expect("info").encode()
}

#[test]
fn an_info_dictionary_from_peers_keeps_its_private_flag() {
    let info = info_of(&two_files(Version::V1).private());
    assert!(Metainfo::from_info(&info).expect("parses").is_private());
    let public = info_of(&two_files(Version::V1));
    assert!(!Metainfo::from_info(&public).expect("parses").is_private());
}

#[test]
fn fetched_metadata_is_hashed_before_it_is_read() {
    let builder = two_files(Version::Hybrid);
    let info = info_of(&builder);
    let hybrid = Metainfo::parse(&builder.build()).expect("parses").info_hashes();
    let fetched = Metainfo::from_fetched_info(&info, &hybrid).expect("the named torrent");
    assert_eq!(fetched.info_hashes(), hybrid);
    let by_v1 = InfoHashes::new(hybrid.v1(), None).expect("v1");
    let joined = Metainfo::from_fetched_info(&info, &by_v1).expect("a v1 link to a hybrid");
    assert_eq!(joined.info_hashes(), hybrid, "the hybrid's hashes, both");
    let mut wrong = info.clone();
    wrong[info.len() - 2] ^= 1;
    for bytes in [wrong, b"not bencode at all".to_vec()] {
        let refused = Metainfo::from_fetched_info(&bytes, &hybrid).expect_err("refused");
        assert_eq!(refused.kind, MetainfoErrorKind::InfoHashMismatch);
    }
}

#[test]
fn v1_metadata_is_refused_for_a_link_that_names_a_hybrid() {
    let v1_info = info_of(&two_files(Version::V1));
    let v1 = Metainfo::from_info(&v1_info).expect("parses").info_hashes();
    let sha256: [u8; 32] = Sha256::digest(&v1_info).into();
    let named = InfoHashes::new(v1.v1(), Some(sha256)).expect("both");
    let refused = Metainfo::from_fetched_info(&v1_info, &named).expect_err("refused");
    assert_eq!(refused.kind, MetainfoErrorKind::InfoHashMismatch);
}

#[test]
fn a_torrent_keeps_what_a_swarm_needs_to_rebuild_it() {
    let builder = TorrentBuilder::new("album", Version::Hybrid)
        .file(&["a.flac"], bytes(40_000, 1))
        .file(&["b.jpg"], bytes(5_000, 2));
    let torrent = Metainfo::parse(&builder.build()).expect("parses");
    let info = info_of(&builder);
    assert_eq!(torrent.info_bytes().as_ref(), info.as_slice());
    let hashes = torrent.v1_piece_hashes().expect("v1 pieces");
    assert_eq!(hashes.len() as u64, 20 * torrent.piece_count());
    let mut root = builder.root();
    let Some(Bencode::Dict(layers)) = root.entry("piece layers") else {
        panic!("piece layers");
    };
    let Some(Bencode::Bytes(layer)) = layers.values().next() else {
        panic!("one layer");
    };
    assert_eq!(torrent.piece_layer(0).map(|layer| layer.to_vec()), Some(layer.clone()));
    assert_eq!(torrent.piece_layer(2), None, "a file of one piece has none");
    let v2 = Metainfo::parse(&two_files(Version::V2).build()).expect("parses");
    assert_eq!(v2.v1_piece_hashes(), None);
}

#[test]
fn debug_output_names_trackers_by_origin_and_never_dumps_the_torrent() {
    let builder = two_files(Version::V1).tracker("https://tracker.example/abc123passkey/announce");
    let (torrent, sources) = Metainfo::parse_with_sources(&builder.build()).expect("parses");
    let shown = format!("{torrent:?} {sources:?}");
    assert!(shown.contains("https://tracker.example"), "{shown}");
    assert!(!shown.contains("passkey"), "{shown}");
    assert!(shown.len() < 1_000, "{shown}");
}
