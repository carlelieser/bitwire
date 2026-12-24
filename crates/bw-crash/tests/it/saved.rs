//! The folder of reports: named by time and process, the newest ten kept.

use bw_core::time::Timestamp;
use bw_crash::{KEPT, Process};

use crate::support::{installed, panic_with};

#[test]
fn the_eleventh_report_removes_the_oldest() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);

    for second in 1..=11 {
        clock.set(second);
        panic_with("again");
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
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);
    std::fs::create_dir_all(dir.path().join("crashes")).expect("folder");
    std::fs::write(dir.path().join("crashes/notes.txt"), "not a report").expect("write");

    for second in [1_766_590_212, 1_766_590_300] {
        clock.set(second);
        panic_with("named");
    }

    let saved = reports.list().expect("list");
    let names: Vec<&str> = saved.iter().map(|saved| saved.name()).collect();
    assert_eq!(names, ["1766590300-engine.json", "1766590212-engine.json"]);
    assert_eq!(saved[0].time, Timestamp(1_766_590_300));
    assert_eq!(saved[0].process, Process::Engine);
    let text = reports.text(&saved[0]).expect("read");
    let written = std::fs::read_to_string(dir.path().join("crashes/1766590300-engine.json")).expect("read");
    assert_eq!(text, written);
}
