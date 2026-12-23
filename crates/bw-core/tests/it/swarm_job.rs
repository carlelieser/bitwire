//! What a swarm job shows of itself in a log line.

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::ports::SwarmJob;
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};
use bw_testkit::torrent::{TorrentBuilder, Version};

#[test]
fn debug_output_counts_what_a_job_holds_and_never_shows_its_bytes() {
    let builder = TorrentBuilder::new("t", Version::Hybrid)
        .tracker("https://t.example/announce?passkey=secret")
        .file(&["holiday.mov"], vec![0xab; 1 << 20]);
    let torrent = Arc::new(Metainfo::parse(&builder.build()).expect("parses"));
    let job = SwarmJob {
        job: JobId::from_parts(1, 1),
        info_hashes: torrent.info_hashes(),
        torrent: Some(Arc::clone(&torrent)),
        parts: vec![None],
        part_store: None,
        priorities: vec![FilePriority::Normal],
        have: PieceSet::empty(u32::try_from(torrent.piece_count()).expect("few")),
        down: Some(0),
        up: None,
    };
    let shown = format!("{job:?}");
    assert!(
        shown.contains("SwarmJob") && shown.contains("parts: 0"),
        "{shown}"
    );
    for hidden in ["passkey", "secret"] {
        assert!(!shown.contains(hidden), "{hidden} in {shown}");
    }
    let info = torrent.info_bytes().len();
    assert!(
        shown.len() < info,
        "{} bytes shown of a {info}-byte torrent: {shown}",
        shown.len()
    );
}
