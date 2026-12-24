//! Reading symbols in a panic (A-125): one panic at a time reads them, one
//! that comes meanwhile writes its frames unresolved, and Windows reads
//! none, naming each frame's module by its file name alone.

use bw_crash::{Frame, Report, Reports};

use crate::support::{installed, on_thread, panic_with};

/// The reports saved, newest first.
fn saved_reports(reports: &Reports) -> Vec<Report> {
    let saved = reports.list().expect("list");
    saved
        .iter()
        .map(|saved| serde_json::from_str(&reports.text(saved).expect("read")).expect("a report"))
        .collect()
}

#[test]
fn a_panic_while_another_reads_symbols_still_writes_its_frames_unresolved() {
    let dir = tempfile::tempdir().expect("temp dir");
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

#[cfg(windows)]
#[test]
fn on_windows_a_report_names_each_frames_module_and_no_symbol() {
    let dir = tempfile::tempdir().expect("temp dir");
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

#[test]
fn a_module_is_named_by_its_plain_file_name_alone() {
    let long = format!(r"C:\bin\{}.dll", "a".repeat(61));
    let cases = [
        (
            r"C:\Users\someone\AppData\Local\Programs\Bitwire\bitwired.exe",
            Some("bitwired.exe"),
        ),
        (r"C:\Windows\System32\ntdll.dll", Some("ntdll.dll")),
        (r"\\?\C:\Windows\System32\KERNEL32.DLL", Some("KERNEL32.DLL")),
        ("/usr/lib/x86_64-linux-gnu/libc.so.6", Some("libc.so.6")),
        ("bitwire_desktop.exe", Some("bitwire_desktop.exe")),
        (r"C:\Users\someone\Résumé tools\helper.dll", Some("helper.dll")),
        (r"C:\Users\someone\my tool.dll", None),
        (r"C:\Users\someone\Résumé.dll", None),
        (r"C:\Program Files\Tool\", None),
        ("", None),
        (long.as_str(), None),
    ];
    for (path, named) in cases {
        assert_eq!(Frame::module_name(path).as_deref(), named, "{path}");
    }
}
