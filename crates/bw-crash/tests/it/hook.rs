//! The panic hook: a report while the switch is on, of fixed fields only,
//! and the hook before it run once all the same.

use bw_crash::{Channel, Process, Report};
use serde_json::Value;

use crate::support::{installed, keys, only_report, panic_with, previous_calls};

const FIELDS: [&str; 9] = [
    "arch",
    "backtrace",
    "channel",
    "fatal",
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
    assert_eq!(previous_calls(), 1, "the hook before ours");
}

#[test]
fn a_panic_writes_one_report_of_the_fixed_fields() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    let line = panic_with("on");

    assert_eq!(previous_calls(), 1, "the hook before ours");
    let json: Value = serde_json::from_str(&only_report(&reports)).expect("JSON");
    assert_eq!(keys(&json), FIELDS);
    assert_eq!(keys(&json["location"]), ["file", "line"]);
    let frames = json["backtrace"].as_array().expect("frames");
    assert!(!frames.is_empty());
    for frame in frames {
        assert_eq!(keys(frame), ["offset", "symbol"], "{frame}");
    }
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
fn nothing_of_the_person_is_written_neither_the_message_nor_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with("could not open /Users/someone/Downloads/secret.iso from https://example.com/secret.iso");

    let text = only_report(&reports);
    let folders = [
        Some(env!("CARGO_MANIFEST_DIR").to_owned()),
        Some(dir.path().display().to_string()),
        std::env::var("HOME").ok(),
        std::env::var("USERPROFILE").ok(),
    ];
    let words = [
        "could not open",
        "/Users/someone",
        "secret.iso",
        "example.com",
        "https",
    ];
    let secrets = folders.into_iter().flatten().chain(words.map(str::to_owned));
    for secret in secrets.filter(|secret| !secret.is_empty()) {
        assert!(!text.contains(&secret), "{secret} in {text}");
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
    assert_eq!(previous_calls(), 1, "the hook before ours");
}
