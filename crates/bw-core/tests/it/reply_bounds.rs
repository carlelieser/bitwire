//! The worst case of every field of every reply that carries job data,
//! built from the bounds' own constants (ARCHITECTURE §9.2), each within
//! the bound the table gives it. Lists are counted, not built: one entry
//! at its worst, times the most a list holds.

use std::path::PathBuf;

use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::commands::{ConnectionStatus, ConnectionView};
use bw_core::api::job::{JobView, ProbeResult, PublishedChecksum};
use bw_core::api::listing::{MAX_LISTED_BYTES, encoded_len};
use bw_core::checksum::{
    Algorithm, Checksum, ChecksumOrigin, MAX_ALGORITHM_NAME_BYTES, MAX_CHECKSUMS, MAX_DIGEST_BYTES,
};
use bw_core::filename::MAX_NAME_BYTES;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::{AuthChallenge, AuthScheme, DiskFull, JobRecord};
use bw_core::response::{self, ProbeResponse, ResponseHeader};
use bw_core::segment::MAX_SHOWN_RANGES;
use bw_core::text_bounds::{
    JobText, MAX_DIRECTORY_BYTES, MAX_INPUT_BYTES, MAX_LABEL_BYTES, MAX_MESSAGE_BYTES, MAX_ORIGIN_BYTES,
    MAX_VIEW_BYTES,
};

use crate::support::records::record;

/// The most characters of a category's id (bw-app's settings refuse more).
const CATEGORY_ID_CHARS: usize = 64;
/// The most connections a job holds: one per permit (`connections.per_job`).
const MAX_CONNECTIONS: usize = 32;
const KIB: usize = 1024;

/// The worst text to escape: every byte a control character, six bytes as JSON.
fn control(len: usize) -> String {
    "\u{1}".repeat(len)
}

fn root() -> PathBuf {
    PathBuf::from(if cfg!(windows) { r"C:\" } else { "/" })
}

fn longest_checksum(index: usize) -> Checksum {
    let name = format!("{index:x<MAX_ALGORITHM_NAME_BYTES$}");
    let hex = "ab".repeat(MAX_DIGEST_BYTES);
    Checksum::whole_file(Algorithm::Other(name), &hex, ChecksumOrigin::Header).expect("a checksum")
}

/// A job with every text at its bound, as hard to escape as can be, in `state`.
fn worst(state: State) -> JobRecord {
    let root_len = root().as_os_str().len();
    let mut job = JobRecord {
        name: control(MAX_NAME_BYTES),
        input: Locator::from_path(&root().join(control(MAX_INPUT_BYTES - root_len))).expect("a path"),
        directory: Some(root().join(control(MAX_DIRECTORY_BYTES - root_len))),
        error_message: Some(control(MAX_MESSAGE_BYTES)),
        error_challenge: Some(AuthChallenge {
            origin: control(MAX_ORIGIN_BYTES),
            schemes: vec![AuthScheme::Basic, AuthScheme::Digest, AuthScheme::Bearer],
            realm: Some(control(AuthChallenge::MAX_REALM_CHARS)),
        }),
        disk_full: Some(DiskFull {
            volume: control(MAX_LABEL_BYTES),
            needed_bytes: Some(u64::MAX),
        }),
        mime: Some(control(MAX_LABEL_BYTES)),
        category: control(CATEGORY_ID_CHARS),
        truncated: vec![
            JobText::ErrorMessage,
            JobText::Mime,
            JobText::DiskFullVolume,
            JobText::Origin,
        ],
        ..record(state)
    };
    job.checksums = (0..MAX_CHECKSUMS).map(longest_checksum).collect();
    job
}

fn failed() -> State {
    State::Failed(Failure {
        kind: JobErrorKind::AuthRequired,
        failed_step: None,
    })
}

fn disk_full() -> State {
    State::Paused {
        reason: PauseReason::DiskFull,
        resume_step: None,
    }
}

#[test]
fn the_largest_view_of_a_failed_or_paused_job_is_within_its_bound() {
    for state in [failed(), disk_full()] {
        let view = JobView::new(&worst(state), |_| true);

        assert!(
            encoded_len(&view) <= MAX_VIEW_BYTES,
            "{state:?}: {} bytes",
            encoded_len(&view)
        );
    }
}

/// The largest answer a server's response can leave: every header at its
/// bound, counted from one.
fn largest_response_bytes() -> usize {
    let header = ResponseHeader {
        name: control(response::MAX_NAME_BYTES),
        value: Some(control(response::MAX_VALUE_BYTES)),
        is_value_cut: true,
        count: Some(u32::MAX),
    };
    let bare = ProbeResponse {
        status: 599,
        headers: Vec::new(),
        omitted_headers: u32::MAX,
        answered_by: Some(control(MAX_ORIGIN_BYTES)),
    };
    encoded_len(&bare) + response::MAX_HEADERS * (encoded_len(&header) + 1)
}

#[test]
fn a_requests_view_with_its_last_response_is_within_its_bound() {
    // The request options are 64 KiB in all, escaped six bytes a byte.
    let options = 6 * bw_core::request_rules::MAX_TOTAL_BYTES;

    assert!(options + largest_response_bytes() <= 600 * KIB);
}

#[test]
fn a_segments_view_is_within_its_bound() {
    let pair = encoded_len(&[u64::MAX, u64::MAX]) + 1;
    let lists = 2 * MAX_SHOWN_RANGES * pair + encoded_len(&u64::MAX) + 64;

    assert!(lists <= 360 * KIB, "{lists} bytes");
}

#[test]
fn a_jobs_connections_are_within_their_bound() {
    let one = ConnectionView {
        status: ConnectionStatus::Connecting,
        host: Some(control(MAX_ORIGIN_BYTES)),
        remaining: [u64::MAX, u64::MAX],
        bytes_per_second: u64::MAX,
        is_racer: true,
        retries: u32::MAX,
    };

    assert!(MAX_CONNECTIONS * (encoded_len(&one) + 1) <= 64 * KIB);
}

#[test]
fn a_probes_reply_is_within_its_bound() {
    let reply = ProbeResult {
        size: Some(u64::MAX),
        has_ranges: true,
        suggested_name: Some(control(MAX_NAME_BYTES)),
        mime: Some(control(MAX_LABEL_BYTES)),
        published_checksum: Some(PublishedChecksum {
            checksum: format!(
                "{}:{}",
                "x".repeat(MAX_ALGORITHM_NAME_BYTES),
                "ab".repeat(MAX_DIGEST_BYTES)
            ),
            url: control(MAX_INPUT_BYTES + ".sha512".len()),
        }),
        truncated: vec![JobText::Name, JobText::Mime],
    };

    assert!(encoded_len(&reply) <= 400 * KIB);
}

#[test]
fn a_job_get_with_every_include_fits_a_message() {
    let parts = [MAX_VIEW_BYTES, 600 * KIB, 360 * KIB, 64 * KIB];

    assert!(parts.iter().sum::<usize>() <= 3 * KIB * KIB);
    const _: () = assert!(3 * 1024 * 1024 < MAX_FRAME_LEN);
    const _: () = assert!(MAX_VIEW_BYTES < MAX_LISTED_BYTES);
}
