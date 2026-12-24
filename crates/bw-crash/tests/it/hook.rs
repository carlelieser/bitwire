//! The panic hook: a report while the switch is on, of fixed fields only.

use bw_crash::{Channel, Process, Report};
use serde_json::Value;

use crate::support::{installed, keys, only_report, panic_with};

const FIELDS: [&str; 8] = [
    "arch",
    "backtrace",
    "channel",
    "location",
    "os",
    "osVersion",
    "process",
    "version",
];

#[test]
fn while_the_switch_is_off_a_panic_writes_nothing() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, _switch, _) = installed(dir.path());

    panic_with("off");

    assert_eq!(reports.list().expect("list"), []);
}

#[test]
fn a_panic_writes_one_report_of_the_fixed_fields() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    let line = panic_with("on");

    let text = only_report(&reports);
    let json: Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(keys(&json), FIELDS);
    assert_eq!(keys(&json["location"]), ["file", "line"]);
    let report: Report = serde_json::from_value(json).expect("a report");
    assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(report.channel, Channel::of(env!("CARGO_PKG_VERSION")));
    assert_eq!(report.os, std::env::consts::OS);
    assert_eq!(report.arch, std::env::consts::ARCH);
    assert_eq!(report.process, Process::Engine);
    let location = report.location.expect("a place in Bitwire's source");
    assert_eq!(
        (location.file.as_str(), location.line),
        ("crates/bw-crash/tests/it/support.rs", line)
    );
    let symbols: Vec<&str> = report
        .backtrace
        .iter()
        .filter_map(|frame| frame.symbol.as_deref())
        .collect();
    assert!(
        symbols.iter().any(|symbol| symbol.contains("panic_with")),
        "{symbols:?}"
    );
}

#[test]
fn the_message_is_never_written_nor_the_path_and_link_in_it() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with("could not open /Users/someone/Downloads/secret.iso from https://example.com/secret.iso");

    let text = only_report(&reports);
    for secret in [
        "could not open",
        "/Users/someone",
        "secret.iso",
        "example.com",
        "https",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

#[test]
fn a_report_that_cannot_be_written_leaves_the_panic_as_it_was() {
    let dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(dir.path().join("crashes"), "a file in the folder's place").expect("write");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with("unwritten");

    assert!(reports.list().is_err(), "the folder is a file");
}
