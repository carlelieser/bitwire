//! The panic hook: a report while the switch is on, of fixed fields only,
//! and the hook before it run once all the same.

use bw_crash::{Channel, Process, Report};
use serde_json::Value;

use crate::support::{installed, keys, only_report, panic_with, previous_calls, strings};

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
        assert_eq!(keys(frame), ["module", "offset", "symbol"], "{frame}");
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
    // Windows reads no symbol in a panic (`symbols::on_windows_…`).
    let is_named = |symbol: &&str| symbol.contains("panic_with");
    assert!(cfg!(windows) || symbols.iter().any(is_named), "{symbols:?}");
}

#[test]
fn nothing_of_the_person_is_written_neither_the_message_nor_a_folder() {
    let dir = tempfile::tempdir().expect("temp dir");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with("could not open /Users/someone/Downloads/secret.iso from https://example.com/secret.iso");

    // Read as parsed, so a Windows path is matched with its `\` as one.
    let json: Value = serde_json::from_str(&only_report(&reports)).expect("JSON");
    let written = strings(&json);
    let folders = [
        Some(env!("CARGO_MANIFEST_DIR").to_owned()),
        Some(dir.path().display().to_string()),
        // Where a module's path would lead: the build's own folder.
        std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.display().to_string())),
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
    // A home of `/`, as some containers have, is in every report's text.
    for secret in secrets.filter(|secret| secret.len() >= 3) {
        let holding: Vec<&&str> = written.iter().filter(|text| text.contains(&secret)).collect();
        assert!(holding.is_empty(), "{secret} in {holding:?}");
    }
    assert_no_user_name(&written);
}

/// No string of `written` is the user's name, or has it as a folder: a
/// name alone is matched whole, as a short one such as `dev` can be part
/// of a symbol.
fn assert_no_user_name(written: &[&str]) {
    let users = ["USER", "USERNAME"].map(|name| std::env::var(name).ok());
    for user in users.into_iter().flatten().filter(|user| user.len() >= 3) {
        let is_named = |text: &&&str| text.split(['/', '\\']).any(|name| name == user);
        let holding: Vec<&&str> = written.iter().filter(is_named).collect();
        assert!(holding.is_empty(), "{user} in {holding:?}");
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
