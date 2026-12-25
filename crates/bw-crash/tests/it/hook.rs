//! The panic hook: a report while the switch is on, of fixed fields only,
//! and the hook before it run once all the same.

use std::path::Path;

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
    let users = user_names();
    assert!(!users.is_empty(), "no name of the user's known to look for");
    assert_no_user_name(&written, &users);
}

/// The names the user is known by here, of three letters or more: the
/// system's user name, and the last folder of the home.
fn user_names() -> Vec<String> {
    let last_folder = |home: String| Some(Path::new(&home).file_name()?.to_str()?.to_owned());
    let named = ["USER", "USERNAME"].map(|name| std::env::var(name).ok());
    let homes = ["HOME", "USERPROFILE"].map(|name| std::env::var(name).ok().and_then(last_folder));
    let names = named.into_iter().chain(homes).flatten();
    names.filter(|name| name.len() >= 3).collect()
}

/// No string of `written` is one of `users`, or has one as a folder: a
/// name alone is matched whole, as a short one such as `dev` can be part
/// of a symbol.
fn assert_no_user_name(written: &[&str], users: &[String]) {
    for user in users {
        let is_named = |text: &&&str| text.split(['/', '\\']).any(|name| name == user);
        let holding: Vec<&&str> = written.iter().filter(is_named).collect();
        assert!(holding.is_empty(), "{user} in {holding:?}");
    }
}

#[test]
#[should_panic(expected = "carol in")]
fn the_check_for_the_users_name_finds_one_given_it() {
    let users = ["carol".to_owned()];
    assert_no_user_name(&["main", r"C:\Users\carol\bitwire.exe"], &users);
}

#[test]
fn the_check_for_the_users_name_passes_a_name_inside_a_word() {
    let users = ["carol".to_owned()];
    assert_no_user_name(&["carolina", "/opt/caroline/bitwire"], &users);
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

/// The files under `folder` whose bytes hold `needle`, by name.
fn holding(folder: &Path, needle: &str) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(holding(&path, needle));
        }
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).expect("a file");
        if bytes
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
        {
            found.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    found
}

/// The capture token (ARCHITECTURE §9.1) reaches no report, even from a
/// panic whose message holds it.
#[test]
fn a_token_in_a_panic_message_reaches_no_report() {
    let dir = tempfile::tempdir().expect("temp dir");
    let token = "c4ptur3-t0k3n-5e1f0d2a9b8c7e6f";
    std::fs::write(bw_core::paths::capture_token(dir.path()), token).expect("the token");
    let (reports, switch, _) = installed(dir.path());
    switch.set(true);

    panic_with(&format!("hello refused for {token}"));

    assert_eq!(reports.list().expect("list the reports").len(), 1);
    assert_eq!(holding(dir.path(), token), [bw_core::paths::CAPTURE_TOKEN]);
}
