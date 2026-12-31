use std::fs::File;
use std::path::Path;

use bw_core::time::Timestamp;
use bw_crash::{Process, Report, Reports};

use crate::support::{from_an_earlier_run, held, installed, names_in, of_process, ours, report_of};

fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_unstable();
    names
}

fn of_process_1(second: i64) -> String {
    format!("{second}-1-0.json")
}

#[test]
fn two_overlapping_runs_of_ten_leave_ten_once_both_quit_cleanly() {
    let dir = crate::support::data_folder();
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
    let dir = crate::support::data_folder();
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
    let dir = crate::support::data_folder();
    let folder = dir.path().join("crashes");
    for second in 1..=12 {
        from_an_earlier_run(&folder, second);
    }

    let (_reports, switch, _) = installed(dir.path());

    assert!(!switch.is_on());
    assert_eq!(names_in(&folder), sorted((3..=12).map(of_process_1)));
}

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
    let dir = crate::support::data_folder();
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
    let dir = crate::support::data_folder();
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
    let dir = crate::support::data_folder();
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

fn write_report(folder: &Path, pid: u32, second: i64, counter: u64, fatal: bool) {
    std::fs::create_dir_all(folder).expect("folder");
    let report = Report {
        fatal,
        ..report_of(Process::Engine)
    };
    let text = serde_json::to_string(&report).expect("JSON");
    std::fs::write(folder.join(format!("{second}-{pid}-{counter}.json")), text).expect("write");
}

fn read_fatal(folder: &Path, name: &str) -> bool {
    let text = std::fs::read_to_string(folder.join(name)).expect("read");
    serde_json::from_str::<Report>(&text).expect("a report").fatal
}

#[test]
fn a_stale_lock_marks_its_last_report_fatal_and_not_earlier_ones() {
    let dir = crate::support::data_folder();
    let folder = dir.path().join("crashes");
    write_report(&folder, 1, 5, 0, false);
    write_report(&folder, 1, 20, 0, false);
    std::fs::write(folder.join("run-1-0.lock"), "").expect("a stale lock");

    let _reports = held(dir.path());

    assert!(
        !read_fatal(&folder, "5-1-0.json"),
        "earlier report stays not fatal"
    );
    assert!(read_fatal(&folder, "20-1-0.json"), "last report is marked fatal");
    assert!(!folder.join("run-1-0.lock").exists(), "stale lock removed");
}

#[test]
fn a_stale_lock_leaves_a_last_report_already_fatal() {
    let dir = crate::support::data_folder();
    let folder = dir.path().join("crashes");
    write_report(&folder, 1, 20, 0, true);
    std::fs::write(folder.join("run-1-0.lock"), "").expect("a stale lock");

    let _reports = held(dir.path());

    assert!(read_fatal(&folder, "20-1-0.json"));
}

#[test]
fn a_held_lock_does_not_mark_its_last_report_fatal() {
    let dir = crate::support::data_folder();
    let folder = dir.path().join("crashes");
    write_report(&folder, 1, 20, 0, false);
    let running = File::create(folder.join("run-1-0.lock")).expect("lock file");
    running.try_lock().expect("the other run's lock");

    let _reports = held(dir.path());

    assert!(!read_fatal(&folder, "20-1-0.json"));
}

#[test]
fn a_stale_lock_ignores_a_report_before_its_start() {
    let dir = crate::support::data_folder();
    let folder = dir.path().join("crashes");
    write_report(&folder, 1, 5, 0, false);
    std::fs::write(folder.join("run-1-10.lock"), "").expect("a stale lock");

    let _reports = held(dir.path());

    assert!(
        !read_fatal(&folder, "5-1-0.json"),
        "report from an earlier run with the same id is left"
    );
}
