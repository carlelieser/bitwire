//! Texts a server or the system gives are cut as they are stored, the cut
//! recorded; and a segments view stays within its count however broken
//! the file is.

use bw_core::api::job::{JobView, LogEntryView, ProbeResult};
use bw_core::job::{Failure, JobErrorKind, State};
use bw_core::job_texts::GivenTexts;
use bw_core::log::{LogEntry, LogEvent, LoggedEntry};
use bw_core::ports::{DiskFull, JobRecord, Probe};
use bw_core::segment::{BLOCK_SIZE, ShownBound, shown};
use bw_core::text_bounds::{JobText, MAX_LABEL_BYTES, MAX_MESSAGE_BYTES, MAX_ORIGIN_BYTES};
use bw_core::time::Timestamp;

use crate::support::records::record;

fn failed() -> JobRecord {
    record(State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    }))
}

/// `job` after `edit`, as the engine stores it.
fn stored(mut job: JobRecord, edit: impl FnOnce(&mut JobRecord)) -> JobRecord {
    let given = GivenTexts::of(&job);
    edit(&mut job);
    given.bound(&mut job);
    job
}

#[test]
fn a_given_text_past_its_bound_is_cut_as_it_is_stored_and_the_cut_recorded() {
    let job = stored(failed(), |job| {
        job.error_message = Some("é".repeat(MAX_MESSAGE_BYTES));
        job.mime = Some(format!("text/{}", "x".repeat(MAX_LABEL_BYTES)));
        job.disk_full = Some(DiskFull {
            volume: "v".repeat(MAX_LABEL_BYTES + 1),
            needed_bytes: None,
        });
    });

    let message = job.error_message.as_deref().expect("a message");
    assert_eq!(message.len(), MAX_MESSAGE_BYTES, "cut at a character");
    assert_eq!(job.mime.as_deref().map(str::len), Some(MAX_LABEL_BYTES));
    let order = [JobText::ErrorMessage, JobText::Mime, JobText::DiskFullVolume];
    assert_eq!(job.truncated, order);
    let view = serde_json::to_value(JobView::new(&job, |_| true)).expect("a view");
    assert_eq!(
        view["truncated"],
        serde_json::json!(["errorMessage", "mime", "diskFullVolume"])
    );
}

#[test]
fn a_cut_is_kept_while_its_text_stays_and_forgotten_when_it_is_replaced() {
    let cut = stored(failed(), |job| {
        job.error_message = Some("m".repeat(MAX_MESSAGE_BYTES + 1));
    });

    let kept = stored(cut.clone(), |job| job.completed_bytes = 7);
    let replaced = stored(cut.clone(), |job| job.error_message = Some("reset".to_owned()));
    let cleared = stored(cut, |job| job.error_message = None);

    assert_eq!(kept.truncated, [JobText::ErrorMessage]);
    assert_eq!(replaced.truncated, []);
    assert_eq!(cleared.truncated, []);
}

#[test]
fn a_log_entrys_text_is_cut_to_its_bound_and_says_so() {
    let failed = LogEvent::Retrying {
        error: JobErrorKind::Network,
        message: "m".repeat(MAX_MESSAGE_BYTES + 3),
        retry_at: 5,
        is_truncated: false,
    }
    .bounded();
    let redirected = LogEvent::Redirected {
        to: format!("https://{}", "h".repeat(MAX_ORIGIN_BYTES)),
        is_truncated: false,
    }
    .bounded();
    let short = LogEvent::Redirected {
        to: "https://example.com".to_owned(),
        is_truncated: false,
    };

    let LogEvent::Retrying {
        message,
        is_truncated,
        ..
    } = &failed
    else {
        panic!("{failed:?}");
    };
    assert_eq!((message.len(), *is_truncated), (MAX_MESSAGE_BYTES, true));
    let LogEvent::Redirected { to, is_truncated } = &redirected else {
        panic!("{redirected:?}");
    };
    assert_eq!((to.len(), *is_truncated), (MAX_ORIGIN_BYTES, true));
    assert_eq!(short.clone().bounded(), short);
}

#[test]
fn an_entry_stored_before_the_bounds_is_cut_as_it_is_shown() {
    let logged = LoggedEntry {
        seq: 1,
        entry: LogEntry::connection_failed(
            Timestamp(1),
            JobErrorKind::Network,
            "m".repeat(MAX_MESSAGE_BYTES * 2),
        ),
    };

    let view = serde_json::to_value(LogEntryView::from(&logged)).expect("a view");

    assert_eq!(view["message"].as_str().map(str::len), Some(MAX_MESSAGE_BYTES));
    assert_eq!(view["isTruncated"], true);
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
    assert_eq!(reply.truncated, [JobText::Name, JobText::Mime]);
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
