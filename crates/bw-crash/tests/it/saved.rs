//! The folder of reports: named by time and process, the newest ten kept,
//! nothing half written left behind, and the owner's alone.

use bw_core::time::Timestamp;
use bw_crash::{KEPT, Location, Process, Report, Reports};

use crate::support::{names_in, report_of};

#[test]
fn the_eleventh_report_removes_the_oldest() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = Reports::in_data_dir(dir.path());

    for second in 1..=11 {
        reports
            .keep(&report_of(Process::Engine), Timestamp(second))
            .expect("kept");
    }

    let saved = reports.list().expect("list");
    let times: Vec<i64> = saved.iter().map(|saved| saved.time.0).collect();
    assert_eq!(KEPT, 10);
    assert_eq!(times, (2..=11).rev().collect::<Vec<_>>());
    assert!(!dir.path().join("crashes/1-engine.json").exists());
}

#[test]
fn a_report_is_named_by_its_time_and_process_and_listed_newest_first() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = Reports::in_data_dir(dir.path());
    std::fs::create_dir(dir.path().join("crashes")).expect("folder");
    std::fs::write(dir.path().join("crashes/notes.txt"), "not a report").expect("write");

    for second in [1_766_590_212, 1_766_590_300] {
        reports
            .keep(&report_of(Process::Engine), Timestamp(second))
            .expect("kept");
    }

    let saved = reports.list().expect("list");
    let names: Vec<&str> = saved.iter().map(|saved| saved.name()).collect();
    assert_eq!(names, ["1766590300-engine.json", "1766590212-engine.json"]);
    assert_eq!(saved[0].time, Timestamp(1_766_590_300));
    assert_eq!(saved[0].process, Process::Engine);
    let text = reports.text(&saved[0]).expect("read");
    let written = std::fs::read_to_string(dir.path().join("crashes/1766590300-engine.json")).expect("read");
    assert_eq!(text, written);
    assert_eq!(
        names_in(&dir.path().join("crashes")),
        ["1766590212-engine.json", "1766590300-engine.json", "notes.txt"]
    );
}

/// A report of a panic not known to be fatal, from `file`.
fn not_fatal_from(file: &str) -> Report {
    Report {
        fatal: false,
        location: Some(Location {
            file: file.to_owned(),
            line: 1,
        }),
        ..report_of(Process::Engine)
    }
}

/// The only report saved.
fn kept(reports: &Reports) -> Report {
    let saved = reports.list().expect("list");
    assert_eq!(saved.len(), 1, "{saved:?}");
    serde_json::from_str(&reports.text(&saved[0]).expect("read")).expect("a report")
}

#[test]
fn of_two_reports_of_one_process_in_one_second_the_first_is_kept() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = Reports::in_data_dir(dir.path());
    let first = not_fatal_from("crates/a.rs");

    reports.keep(&first, Timestamp(5)).expect("kept");
    reports
        .keep(&not_fatal_from("crates/b.rs"), Timestamp(5))
        .expect("left out");

    assert_eq!(kept(&reports), first);
}

#[test]
fn a_crash_takes_the_second_of_an_earlier_report() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = Reports::in_data_dir(dir.path());
    let crash = report_of(Process::Engine);

    reports
        .keep(&not_fatal_from("crates/a.rs"), Timestamp(5))
        .expect("kept");
    reports.keep(&crash, Timestamp(5)).expect("kept over it");

    assert_eq!(kept(&reports), crash);
    assert_eq!(names_in(&dir.path().join("crashes")), ["5-engine.json"]);
}

#[test]
fn a_report_half_written_before_is_removed_by_the_next_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    std::fs::create_dir(&folder).expect("folder");
    std::fs::write(folder.join("5-engine.json.partial"), "{\"vers").expect("write");
    std::fs::write(folder.join("5-desktop.json.partial"), "{\"vers").expect("write");
    let reports = Reports::in_data_dir(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(10))
        .expect("kept");

    assert_eq!(
        names_in(&folder),
        ["10-engine.json", "5-desktop.json.partial"],
        "another process's is its own to finish"
    );
}

#[test]
fn a_report_makes_no_data_folder_that_is_gone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let gone = dir.path().join("data");
    let reports = Reports::in_data_dir(&gone);

    let kept = reports.keep(&report_of(Process::Engine), Timestamp(1));

    assert!(kept.is_err());
    assert!(!gone.exists());
}

#[cfg(unix)]
#[test]
fn the_folder_and_its_reports_are_the_owners_alone() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let reports = Reports::in_data_dir(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(1))
        .expect("kept");

    let mode =
        |path: &std::path::Path| std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode(&dir.path().join("crashes")), 0o700);
    assert_eq!(mode(&dir.path().join("crashes/1-engine.json")), 0o600);
}
