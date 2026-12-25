//! Test code waits on events, never on the real clock (CONTRIBUTING.md,
//! "Tests"). Finds real sleeps and real clock reads in test code, Tokio
//! timers in test files whose tests do not pause time, and Tokio timers in
//! paused tests over real sockets.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::library_time;
use crate::paused_sockets;
use crate::settling;

/// Test code, and library code of the test-support crates, that reads the
/// real clock for a reason, by path from the root.
pub const ALLOWED: &[(&str, &str)] = &[
    ("crates/bw-testkit/src/bench.rs", "benchmarks measure real time"),
    (
        "crates/bw-testkit/src/fakes/clock.rs",
        "an origin the fake clock never waits on",
    ),
    (
        "crates/bw-app/src/segmented/adapt.rs",
        "an origin for arithmetic on instants",
    ),
    (
        "apps/desktop/tests/it/update.rs",
        "an origin for arithmetic on instants",
    ),
    (
        "crates/bw-testkit/src/fakes/manual_clock.rs",
        "an origin the manual clock never waits on",
    ),
    (
        "apps/desktop/tests/stop/clock.rs",
        "an origin the manual clock never waits on",
    ),
    (
        "crates/bw-testkit/src/fakes/paused_clock.rs",
        "a clock made of Tokio timers: it moves only in a test that paused Tokio's time",
    ),
    (
        "crates/bw-testkit/src/server/tls.rs",
        "dates a test certificate by the real day; nothing waits on it",
    ),
    (
        "apps/desktop/tests/it/link_kept.rs",
        "polls a real child process until the system reports it ended; no clock the test owns is involved",
    ),
    (
        "crates/bw-rpc-client/tests/it/detach.rs",
        "waits on a real child process and a real signal, which no injected clock moves",
    ),
    (
        "crates/bw-rpc-client/tests/it/reap.rs",
        "polls a real child process until the system reports it ended or collected; no clock the test owns is involved",
    ),
];

/// Folders never scanned: build output, dependencies, and fixtures.
const SKIPPED: &[&str] = &["target", "node_modules", ".git", ".claude", "fuzz", "fixtures"];

/// Calls that sleep on or read the real clock, whatever imports a file has.
const REAL_CLOCK: &[&str] = &["thread::sleep", "SystemTime::now"];

/// A line of test code that depends on real time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub why: &'static str,
}

impl fmt::Display for Finding {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}: {}", self.path.display(), self.line, self.why)
    }
}

/// Every finding under `root`, by path and line.
pub fn check(root: &Path) -> io::Result<Vec<Finding>> {
    let mut findings = Vec::new();
    for path in rust_files(root)? {
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        if is_allowed(&relative) {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        let Some(first) = first_test_line(&relative, &text) else {
            continue;
        };
        findings.extend(check_file(&relative, &text, first));
    }
    findings.sort_by(|left, right| (&left.path, left.line).cmp(&(&right.path, right.line)));
    Ok(findings)
}

fn is_allowed(relative: &Path) -> bool {
    ALLOWED.iter().any(|(allowed, _)| relative == Path::new(allowed))
}

/// Where test code starts in a file: everywhere in a test folder and in
/// the test kit, after `#[cfg(test)]` elsewhere, nowhere in benches.
fn first_test_line(relative: &Path, text: &str) -> Option<usize> {
    let folders: Vec<_> = relative.components().map(|part| part.as_os_str()).collect();
    if folders.iter().any(|folder| *folder == "benches") {
        return None;
    }
    let is_test_folder = folders.iter().any(|folder| *folder == "tests");
    if is_test_folder || relative.starts_with("crates/bw-testkit/src") {
        return Some(0);
    }
    text.lines().position(|line| line.trim() == "#[cfg(test)]")
}

fn check_file(relative: &Path, text: &str, first: usize) -> Vec<Finding> {
    if library_time::is_support_library(relative) {
        let mut findings = library_time::check_file(relative, text);
        findings.extend(settling::check_file(relative, text, first));
        return findings;
    }
    let is_tokio_instant = imports_tokio_instant(text);
    let has_real_time_test = has_unpaused_tokio_test(text);
    let lines = text.lines().enumerate().skip(first);
    let code = lines.filter(|(_, line)| !line.trim_start().starts_with("//"));
    let mut findings: Vec<Finding> = code
        .filter_map(|(index, line)| {
            let why = why_real_time(line, is_tokio_instant, has_real_time_test)?;
            Some(Finding {
                path: relative.to_path_buf(),
                line: index + 1,
                why,
            })
        })
        .collect();
    findings.extend(settling::check_file(relative, text, first));
    findings.extend(paused_sockets::check_file(relative, text, first));
    findings
}

fn why_real_time(line: &str, is_tokio_instant: bool, has_real_time_test: bool) -> Option<&'static str> {
    if REAL_CLOCK.iter().any(|call| line.contains(call)) {
        return Some("sleeps on or reads the real clock");
    }
    let is_std_now = line.contains("Instant::now") && !line.contains("tokio::time::Instant::now");
    if is_std_now && !is_tokio_instant {
        return Some("reads std's monotonic clock");
    }
    if has_real_time_test && line.contains("tokio::time::") {
        return Some("uses a Tokio timer in a file whose tests run on real time");
    }
    None
}

/// Whether `Instant` names Tokio's in this file.
fn imports_tokio_instant(text: &str) -> bool {
    if text.contains("use tokio::time::Instant;") {
        return true;
    }
    text.split("tokio::time::{").skip(1).any(|rest| {
        let group = rest.split('}').next().unwrap_or_default();
        group.split(',').any(|name| name.trim() == "Instant")
    })
}

/// Whether some `#[tokio::test]` here runs on real time.
fn has_unpaused_tokio_test(text: &str) -> bool {
    let mut attributes = text
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("#[tokio::test"));
    attributes.any(|line| !line.contains("start_paused = true"))
}

/// Every `.rs` file under `root`, outside [`SKIPPED`] folders.
fn rust_files(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if path.is_dir() && !SKIPPED.contains(&name) {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    Ok(files)
}
