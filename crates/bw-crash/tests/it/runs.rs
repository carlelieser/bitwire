//! Each writing process holds its run's lock in the folder; another's
//! pruning leaves a running process's reports, removes them once its run is
//! over, and removes the locks of runs that are over (A-125). The running
//! process is played here by a lock this test holds on a file of its own,
//! as the system tells one open file's lock from another's.

use std::fs::{File, TryLockError};
use std::path::Path;

use bw_core::time::Timestamp;
use bw_crash::{Process, Reports};

use crate::support::{from_an_earlier_run, held, names_in, ours, report_of};

/// The lock of process 1's run that started at `start`, held until the
/// file is dropped.
fn running_as_process_1(folder: &Path, start: i64) -> File {
    std::fs::create_dir_all(folder).expect("folder");
    let file = File::create(folder.join(format!("run-1-{start}.lock"))).expect("lock file");
    file.try_lock().expect("the lock is free");
    file
}

/// Process 1's reports of `seconds`, as [`names_in`] gives them.
fn of_process_1(seconds: std::ops::Range<i64>) -> impl Iterator<Item = String> {
    seconds.map(|second| format!("{second}-1-0.json"))
}

fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_unstable();
    names
}

fn keep_a_crash(reports: &Reports, second: i64) {
    reports
        .keep(&report_of(Process::Engine), Timestamp(second))
        .expect("kept");
}

#[test]
fn another_processs_pruning_keeps_a_running_processs_reports() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let _running = running_as_process_1(&folder, 0);
    for second in 20..30 {
        from_an_earlier_run(&folder, second);
    }
    let reports = held(dir.path());

    keep_a_crash(&reports, 30);

    assert_eq!(
        names_in(&folder),
        sorted(of_process_1(20..30).chain([ours(30, 0)]))
    );
}

#[test]
fn once_that_run_is_over_its_reports_go_and_so_does_its_lock() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let running = running_as_process_1(&folder, 0);
    for second in 20..30 {
        from_an_earlier_run(&folder, second);
    }
    let reports = held(dir.path());
    keep_a_crash(&reports, 30);

    drop(running);
    keep_a_crash(&reports, 31);

    let kept = of_process_1(22..30).chain([ours(30, 0), ours(31, 1)]);
    assert_eq!(names_in(&folder), sorted(kept));
    assert!(!folder.join("run-1-0.lock").exists());
}

#[test]
fn a_lock_no_process_holds_is_removed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let reports = held(dir.path());
    std::fs::write(folder.join("run-7-0.lock"), "").expect("a stale lock");

    keep_a_crash(&reports, 1);

    assert!(!folder.join("run-7-0.lock").exists());
    let own = format!("run-{}-0.lock", std::process::id());
    assert!(folder.join(own).exists(), "this run's lock is held still");
}

#[test]
fn a_report_of_an_earlier_process_with_a_running_ones_id_is_pruned() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    let _running = running_as_process_1(&folder, 25);
    for second in 15..30 {
        from_an_earlier_run(&folder, second);
    }
    let reports = held(dir.path());

    keep_a_crash(&reports, 30);

    // The newest ten stay, whatever their run; of the older ones, none is
    // the running process's, which started at 25, so they go.
    let kept = of_process_1(21..30).chain([ours(30, 0)]);
    assert_eq!(names_in(&folder), sorted(kept));
}

#[test]
fn this_runs_own_lock_is_held_while_it_runs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let _reports = held(dir.path());
    let own = dir
        .path()
        .join(format!("crashes/run-{}-0.lock", std::process::id()));

    let tried = File::open(own).expect("this run's lock").try_lock();

    assert!(matches!(tried, Err(TryLockError::WouldBlock)), "{tried:?}");
}

#[test]
fn a_process_that_cannot_hold_its_lock_writes_no_report() {
    let dir = tempfile::tempdir().expect("temp dir");
    let folder = dir.path().join("crashes");
    std::fs::create_dir(&folder).expect("folder");
    let taken = File::create(folder.join(format!("run-{}-7.lock", std::process::id()))).expect("lock");
    taken.try_lock().expect("the lock is free");
    let reports = Reports::in_data_dir(dir.path());

    let is_held = reports.hold_run(Timestamp(7));
    let kept = reports.keep(&report_of(Process::Engine), Timestamp(8));

    assert!(is_held.is_err());
    assert!(kept.is_err());
    assert_eq!(reports.list().expect("list"), []);
}
