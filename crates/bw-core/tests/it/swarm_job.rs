//! What a swarm job shows of itself in a log line, and the refusal of
//! one that does not fit its torrent.

use std::sync::Arc;

use bw_core::ids::JobId;
use bw_core::job::JobErrorKind;
use bw_core::ports::{ProtocolError, Retry, SwarmJob};
use bw_core::torrent::{FilePriority, Metainfo, PieceSet};
use bw_testkit::torrent::{TorrentBuilder, Version};

fn job() -> (SwarmJob, Arc<Metainfo>) {
    let builder = TorrentBuilder::new("t", Version::Hybrid).file(&["holiday.mov"], vec![0xab; 1 << 20]);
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
        is_discovery_allowed: true,
    };
    (job, torrent)
}

#[test]
fn a_job_with_one_part_too_few_is_refused_as_internal() {
    let (mut job, _) = job();
    assert!(job.check().is_ok(), "the job fits");
    job.parts.clear();
    let Err(ProtocolError::Failed(failure)) = job.check() else {
        panic!("a job with one part too few was not refused");
    };
    assert_eq!(
        (failure.kind, failure.retry),
        (JobErrorKind::Internal, Retry::Fatal)
    );
}

#[test]
fn debug_output_counts_what_a_job_holds_and_never_shows_its_bytes() {
    let (job, torrent) = job();
    let shown = format!("{job:?}");
    assert!(
        shown.contains("SwarmJob") && shown.contains("parts: 0"),
        "{shown}"
    );
    let info = torrent.info_bytes().len();
    assert!(
        shown.len() < info,
        "{} bytes shown of a {info}-byte torrent: {shown}",
        shown.len()
    );
}
