//! Texts a server or the system gives are cut as they are stored, and a
//! view names the cut ones it shows; and a segments view stays within its
//! count however broken the file is.

use bw_core::api::job::{JobView, ProbeResult};
use bw_core::bounded::{Label, Message};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::ports::{DiskFull, JobRecord, Probe, RecordedFailure};
use bw_core::segment::{BLOCK_SIZE, ShownBound, shown};
use bw_core::text_bounds::{JobText, MAX_LABEL_BYTES, MAX_MESSAGE_BYTES};
use serde_json::json;

use crate::support::records::record;

fn failed() -> JobRecord {
    record(State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    }))
}

/// `job` holding a reason, a media type, and a full volume's name, each
/// past its bound as it was given.
fn given_long(job: JobRecord) -> JobRecord {
    JobRecord {
        failure: Some(RecordedFailure::said(Message::cut("é".repeat(MAX_MESSAGE_BYTES)))),
        mime: Some(Label::cut(format!("text/{}", "x".repeat(MAX_LABEL_BYTES)))),
        disk_full: Some(DiskFull {
            volume: Label::cut("v".repeat(MAX_LABEL_BYTES + 1)),
            needed_bytes: None,
        }),
        ..job
    }
}

#[test]
fn a_given_text_past_its_bound_is_cut_as_it_is_stored_and_named_in_the_view() {
    let job = given_long(failed());

    let view = serde_json::to_value(JobView::new(&job, |_| true)).expect("a view");

    let message = job.failure_message().expect("a message");
    assert_eq!(message.len(), MAX_MESSAGE_BYTES, "cut at a character");
    assert_eq!(job.mime.as_deref().map(str::len), Some(MAX_LABEL_BYTES));
    assert_eq!(view["cut"], json!(["errorMessage", "mime", "diskFullVolume"]));
}

#[test]
fn a_cut_reason_is_not_named_while_no_error_is_shown() {
    let job = given_long(record(State::Queued));

    let view = serde_json::to_value(JobView::new(&job, |_| true)).expect("a view");

    assert_eq!(view["error"], serde_json::Value::Null);
    assert_eq!(view["cut"], json!(["mime", "diskFullVolume"]));
}

#[test]
fn a_cut_is_forgotten_when_its_text_is_replaced() {
    let mut job = given_long(failed());

    job.failure = Some(RecordedFailure::said(Message::cut("reset")));

    assert!(!job.cut_texts().contains(JobText::ErrorMessage));
    assert!(job.cut_texts().contains(JobText::Mime));
}

#[test]
fn a_probes_name_and_media_type_are_cut_in_its_reply_and_named() {
    let probe = Probe {
        suggested_name: Some("n".repeat(4 * 1024)),
        mime: Some(
            format!("text/{}", "x".repeat(2 * MAX_LABEL_BYTES))
                .parse()
                .expect("a media type"),
        ),
        ..Probe::default()
    };

    let reply = ProbeResult::from(&probe);

    assert_eq!(
        reply.suggested_name.as_deref().map(str::len),
        Some(bw_core::filename::MAX_NAME_BYTES)
    );
    assert_eq!(reply.mime.as_deref().map(str::len), Some(MAX_LABEL_BYTES));
    assert_eq!(reply.cut.names(), [JobText::Name, JobText::Mime]);
}

/// Every other block of `blocks`, from the first.
fn every_other(blocks: u64) -> Vec<std::ops::Range<u64>> {
    (0..blocks)
        .step_by(2)
        .map(|block| block * BLOCK_SIZE..(block + 1) * BLOCK_SIZE)
        .collect()
}

#[test]
fn ranges_within_the_bound_are_shown_exactly() {
    let complete = every_other(8);
    let bound = ShownBound {
        size: Some(8 * BLOCK_SIZE),
        max_ranges: 4,
    };

    let view = shown(&complete, &[], bound);

    assert_eq!(view.complete, complete);
    assert_eq!(view.cell_bytes, None);
}

#[test]
fn ranges_past_the_bound_are_read_in_cells_never_showing_more_done_than_is() {
    let size = 64 * BLOCK_SIZE;
    let mut complete = every_other(32);
    complete.push(32 * BLOCK_SIZE..size);
    let failed = vec![BLOCK_SIZE..BLOCK_SIZE + 1, 5 * BLOCK_SIZE..5 * BLOCK_SIZE + 2];
    let bound = ShownBound {
        size: Some(size),
        max_ranges: 4,
    };

    let view = shown(&complete, &failed, bound);

    // 64 blocks in at most 4 cells: 16 blocks a cell.
    let cell = 16 * BLOCK_SIZE;
    assert_eq!(view.cell_bytes, Some(cell));
    assert_eq!(
        view.complete,
        vec![32 * BLOCK_SIZE..size],
        "half-done cells are not complete"
    );
    assert_eq!(
        view.failed,
        vec![0..cell],
        "a cell with any failed byte is failed"
    );
    assert!(view.complete.len() <= 4 && view.failed.len() <= 4);
}
