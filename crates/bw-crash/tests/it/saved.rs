//! The folder of reports: each under a name of its own, by its time and
//! the process that wrote it, never written over; the newest ten kept, and
//! the current run's beyond them while it runs; and the owner's alone.

use bw_core::time::Timestamp;
use bw_crash::{KEPT, Location, Process, Report, Reports, Saved};

use crate::support::{from_an_earlier_run, held, names_in, ours, report_of};

/// `names`, sorted as [`names_in`] gives them.
fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_unstable();
    names
}

#[test]
fn a_report_removes_the_oldest_of_an_earlier_run_beyond_ten() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    for second in 20..30 {
        from_an_earlier_run(&folder, second);
    }
    let reports = held(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(30))
        .expect("kept");

    assert_eq!(KEPT, 10);
    let earlier = (21..30).map(|second| format!("{second}-1-0.json"));
    assert_eq!(names_in(&folder), sorted(earlier.chain([ours(30, 0)])));
}

#[test]
fn a_report_of_a_clock_set_back_is_kept_beyond_ten_while_its_run_lasts() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    for second in 20..30 {
        from_an_earlier_run(&folder, second);
    }
    let reports = held(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(5))
        .expect("kept");
    let while_it_runs = names_in(&folder);
    bw_crash::end_runs();

    let earlier = || (20..30).map(|second| format!("{second}-1-0.json"));
    assert_eq!(while_it_runs, sorted(earlier().chain([ours(5, 0)])));
    assert_eq!(
        names_in(&folder),
        sorted(earlier()),
        "the oldest goes once it is over"
    );
}

#[test]
fn a_report_is_named_by_its_time_and_process_and_listed_newest_first() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());
    std::fs::write(dir.path().join("crashes/notes.txt"), "not a report").expect("write");

    for second in [1_766_590_212, 1_766_590_300] {
        reports
            .keep(&report_of(Process::Engine), Timestamp(second))
            .expect("kept");
    }

    let saved = reports.list().expect("list");
    let names: Vec<&str> = saved.iter().map(|saved| saved.name()).collect();
    assert_eq!(names, [ours(1_766_590_300, 1), ours(1_766_590_212, 0)]);
    assert_eq!(saved[0].time, Timestamp(1_766_590_300));
    assert_eq!(saved[0].pid, std::process::id());
    let text = reports.text(&saved[0]).expect("read");
    let written =
        std::fs::read_to_string(dir.path().join("crashes").join(ours(1_766_590_300, 1))).expect("read");
    assert_eq!(text, written);
    let left = [
        ours(1_766_590_212, 0),
        ours(1_766_590_300, 1),
        "notes.txt".to_owned(),
    ];
    assert_eq!(names_in(&dir.path().join("crashes")), sorted(left));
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

/// The reports saved, as listed.
fn listed(reports: &Reports) -> Vec<Report> {
    let saved = reports.list().expect("list");
    let read = |saved: &Saved| serde_json::from_str(&reports.text(saved).expect("read")).expect("a report");
    saved.iter().map(read).collect()
}

#[test]
fn of_two_reports_of_one_process_in_one_second_the_first_is_kept() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());
    let first = not_fatal_from("crates/a.rs");

    reports.keep(&first, Timestamp(5)).expect("kept");
    reports
        .keep(&not_fatal_from("crates/b.rs"), Timestamp(5))
        .expect("left out");

    assert_eq!(listed(&reports), [first]);
}

#[test]
fn of_two_crashes_in_one_second_both_are_kept_and_the_first_is_listed_first() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());
    let first = report_of(Process::Engine);
    let second = Report {
        location: Some(Location {
            file: "crates/a.rs".to_owned(),
            line: 2,
        }),
        ..report_of(Process::Engine)
    };

    reports.keep(&first, Timestamp(5)).expect("kept");
    reports.keep(&second, Timestamp(5)).expect("kept beside it");

    assert_eq!(listed(&reports), [first, second]);
}

#[test]
fn a_name_another_file_holds_is_passed_over_never_written_over() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    std::fs::create_dir(&folder).expect("folder");
    std::fs::write(folder.join(ours(5, 0)), "another program's").expect("write");
    let reports = held(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(5))
        .expect("kept");

    let held = std::fs::read_to_string(folder.join(ours(5, 0))).expect("read");
    assert_eq!(held, "another program's");
    assert_eq!(names_in(&folder), sorted([ours(5, 0), ours(5, 1)]));
}

#[test]
fn a_report_half_written_before_never_holds_up_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    std::fs::create_dir(&folder).expect("folder");
    let left = format!("{}.partial", ours(5, 0));
    std::fs::write(folder.join(&left), "{\"vers").expect("write");
    let reports = held(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(5))
        .expect("kept");

    assert_eq!(listed(&reports), [report_of(Process::Engine)]);
    assert_eq!(names_in(&folder), sorted([left, ours(5, 1)]));
}

#[test]
fn a_report_half_written_goes_once_ten_are_newer() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    std::fs::create_dir(&folder).expect("folder");
    std::fs::write(folder.join("1-1-0.json.partial"), "{\"vers").expect("write");
    for second in 20..29 {
        from_an_earlier_run(&folder, second);
    }
    let reports = held(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(30))
        .expect("kept");

    let earlier = (20..29).map(|second| format!("{second}-1-0.json"));
    assert_eq!(names_in(&folder), sorted(earlier.chain([ours(30, 0)])));
}

#[test]
fn a_report_makes_no_data_folder_that_is_gone() {
    let dir = tempfile::tempdir().expect("temp dir");
    let gone = dir.path().join("data");
    let reports = Reports::in_data_dir(&gone);

    let is_held = reports.hold_run(Timestamp(0));
    let kept = reports.keep(&report_of(Process::Engine), Timestamp(1));

    assert!(is_held.is_err());
    assert!(kept.is_err());
    assert!(!gone.exists());
}

/// A report's name that is a link to a file outside the folder, there
/// before the list or swapped in after it, is never listed nor read
/// through (#553); an ordinary report beside it still is.
#[cfg(unix)]
#[test]
fn a_report_that_links_outside_the_folder_is_neither_listed_nor_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let elsewhere = tempfile::tempdir().expect("elsewhere");
    let folder = dir.path().join("crashes");
    let reports = held(dir.path());
    let theirs = elsewhere.path().join("theirs.json");
    let text = serde_json::to_string(&not_fatal_from("theirs.rs")).expect("JSON");
    std::fs::write(&theirs, text).expect("a file elsewhere");
    reports
        .keep(&report_of(Process::Engine), Timestamp(5))
        .expect("kept");
    reports
        .keep(&not_fatal_from("crates/a.rs"), Timestamp(6))
        .expect("kept");
    let swapped = reports.list().expect("list").remove(0);
    std::os::unix::fs::symlink(&theirs, folder.join("9-1-0.json")).expect("a link planted");
    std::fs::remove_file(folder.join(swapped.name())).expect("taken away");
    std::os::unix::fs::symlink(&theirs, folder.join(swapped.name())).expect("a link swapped in");

    let listed = listed(&reports);
    let read = reports.text(&swapped);

    assert_eq!(listed, [report_of(Process::Engine)]);
    let error = read.expect_err("read through the link");
    assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied, "{error}");
}

#[cfg(unix)]
#[test]
fn the_folder_and_its_reports_are_the_owners_alone() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());

    reports
        .keep(&report_of(Process::Engine), Timestamp(1))
        .expect("kept");

    let mode =
        |path: &std::path::Path| std::fs::metadata(path).expect("metadata").permissions().mode() & 0o777;
    assert_eq!(mode(&dir.path().join("crashes")), 0o700);
    assert_eq!(mode(&dir.path().join("crashes").join(ours(1, 0))), 0o600);
}
