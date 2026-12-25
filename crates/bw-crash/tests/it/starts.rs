//! A folder is pruned as each process starts, whatever the setting, and as
//! it exits cleanly, once its lock is given back (A-125): the newest ten of
//! the runs that are over are kept once they have all quit.

use std::fs::File;

use bw_core::time::Timestamp;
use bw_crash::{Process, Reports};

use crate::support::{from_an_earlier_run, held, installed, names_in, ours, report_of};

fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_unstable();
    names
}

/// Process 1's report of `second`, as [`names_in`] gives it.
fn of_process_1(second: i64) -> String {
    format!("{second}-1-0.json")
}

#[test]
fn two_overlapping_runs_of_ten_leave_ten_once_both_quit_cleanly() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let reports = held(dir.path());
    let other = File::create(folder.join("run-1-0.lock")).expect("lock file");
    other.try_lock().expect("the other run's lock");
    // The two runs' reports, each second in turn: ours odd, the other's even.
    for second in 1..=20 {
        if second % 2 == 0 {
            from_an_earlier_run(&folder, second);
        } else {
            keep_a_crash(&reports, second);
        }
    }
    assert_eq!(names_in(&folder).len(), 20, "both runs running");

    drop(other);
    bw_crash::end_runs();

    let ours_kept = (11..=19)
        .step_by(2)
        .map(|second| ours(second, (second - 1).unsigned_abs() / 2));
    let kept = (12..=20).step_by(2).map(of_process_1).chain(ours_kept);
    assert_eq!(names_in(&folder), sorted(kept));
    assert_eq!(
        std::fs::read_dir(&folder).expect("folder").count(),
        10,
        "no lock left"
    );
}

#[test]
fn a_run_killed_after_ten_leaves_ten_after_the_next_start() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    // Ten places and its crash; its lock is left, held by nobody.
    for second in 1..=11 {
        from_an_earlier_run(&folder, second);
    }
    std::fs::write(folder.join("run-1-0.lock"), "").expect("a stale lock");

    let _reports = held(dir.path());

    assert_eq!(names_in(&folder), sorted((2..=11).map(of_process_1)));
    assert!(
        !folder.join("run-1-0.lock").exists(),
        "the stale lock removed at start"
    );
}

#[test]
fn with_the_setting_off_a_start_still_prunes() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    for second in 1..=12 {
        from_an_earlier_run(&folder, second);
    }

    let (_reports, switch, _) = installed(dir.path());

    assert!(!switch.is_on());
    assert_eq!(names_in(&folder), sorted((3..=12).map(of_process_1)));
}

#[test]
fn after_a_clean_exit_no_report_is_written() {
    let dir = tempfile::tempdir().expect("temp dir");
    let reports = held(dir.path());

    bw_crash::end_runs();
    let kept = reports.keep(&report_of(Process::Engine), Timestamp(1));

    assert!(kept.is_err());
    assert_eq!(names_in(&dir.path().join("crashes")), Vec::<String>::new());
}

fn keep_a_crash(reports: &Reports, second: i64) {
    reports
        .keep(&report_of(Process::Engine), Timestamp(second))
        .expect("kept");
}
