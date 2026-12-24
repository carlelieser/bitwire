//! A panic the process survives writes a report too, marked not fatal, and
//! a place panics come from again writes one report in a run (A-125).

use bw_crash::Report;

use crate::support::{installed, on_thread, panic_with, previous_calls, the_report};

#[test]
fn a_panic_the_process_survives_writes_one_report_marked_not_fatal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with("a task's");

    assert!(!the_report(&reports).fatal);
}

#[test]
fn a_panic_on_the_processs_main_path_is_marked_fatal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    on_thread(|| {
        let _main = bw_crash::fatal_here();
        panic!("main's");
    });

    assert!(the_report(&reports).fatal);
}

#[test]
fn a_panic_caught_on_the_main_path_is_not_fatal_and_the_next_one_is() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);
    clock.set(1);
    let later = clock.clone();

    on_thread(move || {
        let _main = bw_crash::fatal_here();
        let caught = bw_crash::caught(|| panic!("the system's callback"));
        assert!(caught.is_err());
        later.set(2);
        panic!("main's, after it");
    });

    let saved = reports.list().expect("list");
    let fatal: Vec<(i64, bool)> = saved
        .iter()
        .map(|saved| {
            let report: Report = serde_json::from_str(&reports.text(saved).expect("read")).expect("a report");
            (saved.time.0, report.fatal)
        })
        .collect();
    assert_eq!(fatal, [(2, true), (1, false)]);
}

#[test]
fn ten_panics_from_one_place_write_one_report() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);

    for second in 1..=10 {
        clock.set(second);
        panic_with("again");
    }

    let saved = reports.list().expect("list");
    let times: Vec<i64> = saved.iter().map(|saved| saved.time.0).collect();
    assert_eq!(times, [1]);
    assert_eq!(previous_calls(), 10, "the hook before ours, at each");
}
