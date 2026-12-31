use bw_core::time::Timestamp;
use bw_crash::{Frame, Process, Report, Reports};

use crate::support::{installed, on_thread, panic_with};

fn saved_reports(reports: &Reports) -> Vec<Report> {
    let saved = reports.list().expect("list");
    saved
        .iter()
        .map(|saved| serde_json::from_str(&reports.text(saved).expect("read")).expect("a report"))
        .collect()
}

#[test]
fn a_panic_while_another_reads_symbols_still_writes_its_frames_unresolved() {
    let dir = crate::support::data_folder();
    let (reports, switch, clock) = installed(dir.path());
    switch.set(true);
    let first = bw_crash::symbol_turn().expect("nothing else reads symbols");

    clock.set(1);
    panic_with("while the first panic's symbols are read");
    drop(first);
    clock.set(2);
    on_thread(|| panic!("once they are read"));

    let [after, meanwhile] = saved_reports(&reports).try_into().expect("two reports");
    assert!(!meanwhile.backtrace.is_empty());
    assert!(
        meanwhile.backtrace.iter().all(|frame| frame.symbol.is_none()),
        "{:?}",
        meanwhile.backtrace
    );
    // Windows reads none in any panic.
    assert!(
        cfg!(windows) || after.backtrace.iter().any(|frame| frame.symbol.is_some()),
        "{:?}",
        after.backtrace
    );
    assert!(bw_crash::symbol_turn().is_some(), "the turn is given back");
}

#[test]
fn reading_a_report_strips_the_internal_address_and_module_path() {
    let dir = crate::support::data_folder();
    let (reports, _, _) = installed(dir.path());
    let mut report = crate::support::report_of(Process::Engine);
    report.backtrace.push(Frame {
        symbol: None,
        module: Some("bitwired.exe".to_owned()),
        offset: Some(16),
        address: Some(0x140001000),
        module_path: Some(r"C:\Bitwire\bitwired.exe".to_owned()),
    });
    reports.keep(&report, Timestamp(1)).expect("kept");
    let saved = reports.list().expect("list");
    let read = reports.read(&saved[0]).expect("read");
    assert_eq!(read.backtrace[0].address, None);
    assert_eq!(read.backtrace[0].module_path, None);
    assert_eq!(read.backtrace[0].symbol, None);
    assert_eq!(read.backtrace[0].module.as_deref(), Some("bitwired.exe"));
}

#[cfg(windows)]
#[test]
fn on_windows_a_report_names_each_frames_module_and_no_symbol() {
    let dir = crate::support::data_folder();
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with("on Windows");

    let [report] = saved_reports(&reports).try_into().expect("one report");
    assert!(report.backtrace.iter().all(|frame| frame.symbol.is_none()));
    let modules: Vec<&str> = report
        .backtrace
        .iter()
        .filter_map(|frame| frame.module.as_deref())
        .collect();
    assert!(
        modules.iter().any(|module| module.ends_with(".exe")),
        "{modules:?}"
    );
    assert!(
        modules.iter().all(|module| !module.contains(['\\', '/', ':'])),
        "{modules:?}"
    );
}
