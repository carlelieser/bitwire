//! Given texts are built far past their bounds, as a job stored before them may hold, so a view
//! that forgot a cut fails. Lists are counted, not built.

use std::path::PathBuf;

use bw_core::api::ErrorCause;
use bw_core::api::MAX_FRAME_LEN;
use bw_core::api::commands::{ConnectionStatus, ConnectionView};
use bw_core::api::job::{JobLogView, JobView, MAX_LOG_BYTES, ProbeResult, PublishedChecksum};
use bw_core::api::listing::{MAX_LISTED_BYTES, encoded_len};
use bw_core::api::settings::MAX_CONNECTIONS_PER_JOB;
use bw_core::bounded::{Label, Message, OriginText};
use bw_core::checksum::{
    Algorithm, Checksum, ChecksumOrigin, MAX_ALGORITHM_NAME_BYTES, MAX_CHECKSUMS, MAX_DIGEST_BYTES,
};
use bw_core::filename::MAX_NAME_BYTES;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use bw_core::locator::Locator;
use bw_core::log::{ENTRIES_PER_JOB, JobLog, LogEntry, LoggedEntry};
use bw_core::ports::{
    AuthChallenge, AuthScheme, DiskFull, FailureDetail, JobContent, JobErrors, JobPlacement, JobRecord,
    JobSource, RecordedFailure,
};
use bw_core::response::{self, ProbeResponse, ResponseHeader};
use bw_core::segment::MAX_SHOWN_RANGES;
use bw_core::text_bounds::{
    CutTexts, JobText, MAX_DIRECTORY_BYTES, MAX_INPUT_BYTES, MAX_LABEL_BYTES, MAX_MESSAGE_BYTES,
    MAX_ORIGIN_BYTES, MAX_VIEW_BYTES,
};
use bw_core::time::Timestamp;

use crate::support::records::record;

/// The most characters of a category's id (bw-app's settings refuse more).
const CATEGORY_ID_CHARS: usize = 64;
const MAX_CONNECTIONS: usize = MAX_CONNECTIONS_PER_JOB as usize;
const KIB: usize = 1024;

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

/// Enough that showing it whole passes the view's bound.
const PAST: usize = 4;

fn worst_challenge() -> AuthChallenge {
    AuthChallenge {
        origin: OriginText::cut(control(MAX_ORIGIN_BYTES + 1)),
        schemes: vec![AuthScheme::Basic, AuthScheme::Digest, AuthScheme::Bearer],
        realm: Some(control(AuthChallenge::MAX_REALM_CHARS)),
    }
}

fn worst(state: State) -> JobRecord {
    let mut job = JobRecord {
        source: JobSource {
            input: Locator::from_path(&root().join(control(PAST * MAX_INPUT_BYTES))).expect("a path"),
            name: control(MAX_NAME_BYTES),
            ..record(state).source
        },
        placement: JobPlacement {
            directory: Some(root().join(control(PAST * MAX_DIRECTORY_BYTES))),
            category: control(CATEGORY_ID_CHARS),
            ..record(state).placement
        },
        errors: JobErrors {
            failure: Some(RecordedFailure {
                challenge: Some(worst_challenge()),
                ..RecordedFailure::said(Message::cut(control(MAX_MESSAGE_BYTES + 1)))
            }),
            disk_full: Some(DiskFull::on(
                Label::cut(control(MAX_LABEL_BYTES + 1)),
                Some(u64::MAX),
            )),
            ..record(state).errors
        },
        content: JobContent {
            mime: Some(Label::cut(control(MAX_LABEL_BYTES + 1))),
            ..record(state).content
        },
        ..record(state)
    };
    job.content.checksums = (0..MAX_CHECKSUMS).map(longest_checksum).collect();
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
        assert!(view.cut.contains(JobText::Input) && view.cut.contains(JobText::Directory));
    }
}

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
        answered_by: Some(OriginText::cut(control(MAX_ORIGIN_BYTES + 1))),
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
        cut: cut(&[JobText::Name, JobText::Mime]),
    };

    assert!(encoded_len(&reply) <= 400 * KIB);
}

fn cut(texts: &[JobText]) -> CutTexts {
    let mut cut = CutTexts::default();
    texts.iter().for_each(|text| cut.note(*text, true));
    cut
}

fn worst_log() -> JobLog {
    let entry = |seq| LoggedEntry {
        seq,
        entry: LogEntry::connection_failed(
            Timestamp(i64::MAX),
            JobErrorKind::Network,
            control(MAX_MESSAGE_BYTES + 1),
        ),
    };
    JobLog {
        entries: (1..=ENTRIES_PER_JOB).map(entry).collect(),
        has_earlier: false,
    }
}

#[test]
fn a_jobs_log_shows_its_newest_entries_within_its_bound() {
    let log = worst_log();

    let view = JobLogView::from_log(&log, None);

    assert!(
        encoded_len(&view) <= MAX_LOG_BYTES,
        "{} bytes",
        encoded_len(&view)
    );
    assert_eq!(view.entries.last().map(|entry| entry.seq), Some(ENTRIES_PER_JOB));
    assert!(view.has_earlier, "the entries left out are said to be");
}

#[test]
fn a_log_after_gap_reports_the_exact_number_dropped() {
    // `first` is the first surviving entry after the cursor; the store and
    // the view bound may both have dropped entries before it.
    let make_log = |first: u64| JobLog {
        entries: (first..=10)
            .map(|seq| LoggedEntry {
                seq,
                entry: LogEntry::connection_failed(Timestamp(0), JobErrorKind::Network, "x".to_owned()),
            })
            .collect(),
        has_earlier: false,
    };

    assert_eq!(
        JobLogView::from_log(&make_log(5), Some(4)).skipped_count,
        None,
        "the next entry is not a gap"
    );
    assert_eq!(
        JobLogView::from_log(&make_log(5), Some(2)).skipped_count,
        Some(2),
        "entries 3 and 4 are in between"
    );
    assert_eq!(
        JobLogView::from_log(&make_log(5), Some(0)).skipped_count,
        Some(4)
    );
    assert_eq!(JobLogView::from_log(&make_log(5), None).skipped_count, None);
}

#[test]
fn a_probes_failure_in_error_data_is_within_its_bound() {
    let cause = ErrorCause {
        kind: JobErrorKind::AuthRequired,
        status: Some(u16::MAX),
        detail: Some(FailureDetail::CredentialsUnavailable),
        challenge: Some(worst_challenge()),
    };

    assert!(encoded_len(&cause) <= 32 * KIB, "{} bytes", encoded_len(&cause));
}

#[test]
fn a_job_get_with_every_include_fits_a_message() {
    let parts = [MAX_VIEW_BYTES, 600 * KIB, 360 * KIB, 64 * KIB, MAX_LOG_BYTES];

    assert!(parts.iter().sum::<usize>() <= 4 * KIB * KIB);
    const _: () = assert!(4 * 1024 * 1024 < MAX_FRAME_LEN);
    const _: () = assert!(MAX_VIEW_BYTES < MAX_LISTED_BYTES);
}
