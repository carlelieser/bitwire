//! A folder is pruned as each process starts, whatever the setting, and as
//! it exits cleanly, once its lock is given back (A-125): the newest ten of
//! every run are kept, and a running one's beyond them, so the newest ten
//! are what is left once they have all quit.

use std::fs::File;
use std::path::Path;

use bw_core::time::Timestamp;
use bw_crash::{Process, Reports};

use crate::support::{from_an_earlier_run, held, installed, names_in, of_process, ours, report_of};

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

/// The engine, process 1, running since 0 with its ten reports of 1 to 10,
/// running until the file is dropped.
fn the_engine_holding_ten(folder: &Path) -> File {
    for second in 1..=10 {
        from_an_earlier_run(folder, second);
    }
    let engine = File::create(folder.join("run-1-0.lock")).expect("lock file");
    engine.try_lock().expect("the engine's lock");
    engine
}

#[test]
fn a_shells_crash_report_survives_its_next_start_while_the_engine_holds_ten() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let _engine = the_engine_holding_ten(&folder);
    // The shell, process 2, crashed at 20: its report and its lock are left.
    of_process(&folder, 2, 20);
    std::fs::write(folder.join("run-2-0.lock"), "").expect("a stale lock");

    let _shell = held(dir.path());

    let kept = (1..=10).map(of_process_1).chain(["20-2-0.json".to_owned()]);
    assert_eq!(names_in(&folder), sorted(kept));
    assert!(!folder.join("run-2-0.lock").exists());
}

#[test]
fn a_shell_that_quits_cleanly_keeps_its_newer_reports_while_the_engine_holds_ten() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let _engine = the_engine_holding_ten(&folder);
    let shell = held(dir.path());
    keep_a_crash(&shell, 20);

    bw_crash::end_runs();

    let kept = (1..=10).map(of_process_1).chain([ours(20, 0)]);
    assert_eq!(names_in(&folder), sorted(kept));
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
