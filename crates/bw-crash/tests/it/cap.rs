//! A run writes at most ten reports not known to be fatal; past them each
//! is counted, and a fatal one is written all the same (A-125).

use bw_core::time::Timestamp;
use bw_crash::{Location, NOT_FATAL_PER_RUN, Process, Report, Reports};

use crate::support::{fatal_by_time, held, report_of};

/// A report not known to be fatal, of a panic from line `line`.
fn not_fatal_at(line: u32) -> Report {
    Report {
        fatal: false,
        location: Some(Location {
            file: "crates/a.rs".to_owned(),
            line,
        }),
        ..report_of(Process::Engine)
    }
}

/// Keeps a report not known to be fatal from each line of `lines`, each in
/// a second of its own, the line's.
fn keep_not_fatal(reports: &Reports, lines: std::ops::RangeInclusive<u32>) {
    for line in lines {
        reports
            .keep(&not_fatal_at(line), Timestamp(i64::from(line)))
            .expect("kept or counted");
    }
}

#[test]
fn the_eleventh_place_of_a_run_is_counted_not_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());

    keep_not_fatal(&reports, 1..=11);

    assert_eq!(NOT_FATAL_PER_RUN, 10);
    let written: Vec<(i64, bool)> = (1..=10).rev().map(|second| (second, false)).collect();
    assert_eq!(fatal_by_time(&reports), written);
    assert_eq!(reports.warning().as_deref(), Some("1 more not written"));
}

#[test]
fn a_crash_past_the_cap_is_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());
    keep_not_fatal(&reports, 1..=12);

    reports
        .keep(&report_of(Process::Engine), Timestamp(20))
        .expect("kept");

    let listed = fatal_by_time(&reports);
    assert_eq!(listed.len(), 11, "{listed:?}");
    assert_eq!(listed[0], (20, true));
    assert_eq!(reports.warning().as_deref(), Some("2 more not written"));
}

#[test]
fn the_warning_counts_each_report_left_out_and_is_none_before_any_is() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());

    keep_not_fatal(&reports, 1..=10);
    let before = reports.warning();
    keep_not_fatal(&reports, 11..=13);

    assert_eq!(before, None);
    assert_eq!(reports.warning().as_deref(), Some("3 more not written"));
}

#[test]
fn a_crash_before_ten_places_leaves_room_for_all_ten() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());
    reports
        .keep(&report_of(Process::Engine), Timestamp(0))
        .expect("kept");

    keep_not_fatal(&reports, 1..=10);

    assert_eq!(fatal_by_time(&reports).len(), 11);
    assert_eq!(reports.warning(), None);
}
