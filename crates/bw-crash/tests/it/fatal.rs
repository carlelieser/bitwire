//! A panic off the main path writes a report too, not known to be fatal; a
//! place that panics again writes one such report in a run; and a crash's
//! report is left out by no limit, nor written over (A-125).

use crate::support::{fatal_by_time, installed, on_thread, panic_with, previous_calls, the_report};

#[test]
fn a_panic_off_the_main_path_writes_one_report_not_known_to_be_fatal() {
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
fn once_the_mark_is_dropped_a_panic_is_not_known_to_be_fatal() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    on_thread(|| {
        drop(bw_crash::fatal_here());
        panic!("after the mark");
    });

    assert!(!the_report(&reports).fatal);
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

    assert_eq!(fatal_by_time(&reports), [(2, true), (1, false)]);
}

#[test]
fn a_crash_from_a_place_that_wrote_a_report_before_writes_one_all_the_same() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);
    clock.set(1);
    let later = clock.clone();

    on_thread(move || {
        let _main = bw_crash::fatal_here();
        let fail = || panic!("from one place");
        assert!(bw_crash::caught(fail).is_err());
        later.set(2);
        fail();
    });

    assert_eq!(fatal_by_time(&reports), [(2, true), (1, false)]);
}

#[test]
fn a_crash_in_the_second_of_an_earlier_report_is_written_beside_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);
    clock.set(1);

    on_thread(|| {
        let _main = bw_crash::fatal_here();
        assert!(bw_crash::caught(|| panic!("caught first")).is_err());
        panic!("main's, in the same second");
    });

    assert_eq!(fatal_by_time(&reports), [(1, false), (1, true)]);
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
