//! A test that pauses Tokio's time over real sockets lets no Tokio timer
//! decide its outcome: whenever the runtime parks while bytes are still in
//! the kernel, paused time jumps to the next timer, a bound or a sleep
//! included. Finds a Tokio `timeout` or `sleep` in a test file that pauses
//! time and opens a real socket or one of the test kit's servers; such a
//! test waits on a manual clock and the server's events instead. Part of
//! `check-test-time`.

use std::path::Path;

use crate::test_time::Finding;

/// Test files whose Tokio timer cannot decide the outcome, by path from
/// the root.
pub const ALLOWED: &[(&str, &str)] = &[
    (
        "crates/bw-testkit/tests/it/fault_server.rs",
        "its one sleep holds a gate shut, to stand for bytes still on their way; the outcome waits on the manual clock",
    ),
    (
        "crates/bw-engine/tests/it/speed_held.rs",
        "its one sleep holds a gate shut, to stand for bytes still on their way; the outcome waits on the manual clock",
    ),
];

/// What a file names when its tests open real sockets.
const SOCKETS: &[&str] = &["FaultServer", "bw_testkit::server", "TcpListener", "TcpStream"];

/// Tokio's timers, as `tokio::time::` names them.
const TIMERS: &[&str] = &["timeout", "sleep", "sleep_until", "timeout_at", "interval"];

/// Findings for one test file, from line `first` on.
pub fn check_file(relative: &Path, text: &str, first: usize) -> Vec<Finding> {
    let is_listed = ALLOWED.iter().any(|(listed, _)| relative == Path::new(listed));
    let is_exposed = pauses_time(text) && opens_sockets(text);
    if is_listed || !is_exposed {
        return Vec::new();
    }
    let imported = imported_timers(text);
    let lines = text.lines().enumerate().skip(first);
    lines
        .filter(|(_, line)| !is_comment_or_import(line))
        .filter(|(_, line)| names_timer(line, &imported))
        .map(|(index, _)| Finding {
            path: relative.to_path_buf(),
            line: index + 1,
            why: "a Tokio timer in a paused test over real sockets; wait on a manual clock and the server's events",
        })
        .collect()
}

fn pauses_time(text: &str) -> bool {
    text.contains("start_paused = true") || text.contains("time::pause()")
}

fn opens_sockets(text: &str) -> bool {
    SOCKETS.iter().any(|name| text.contains(name))
}

fn is_comment_or_import(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("//") || line.starts_with("use ")
}

/// The timers a `use tokio::time::...` line brings in by their own name.
fn imported_timers(text: &str) -> Vec<&'static str> {
    let imports: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("use tokio::time::"))
        .collect();
    let names = |line: &str| -> Vec<String> {
        let list = line.trim_start_matches("use tokio::time::").trim_end_matches(';');
        let list = list.trim_start_matches('{').trim_end_matches('}');
        list.split(',').map(|name| name.trim().to_owned()).collect()
    };
    TIMERS
        .iter()
        .copied()
        .filter(|timer| {
            imports
                .iter()
                .any(|line| names(line).iter().any(|name| name == timer))
        })
        .collect()
}

/// Whether `line` names a Tokio timer by its path, or calls one imported
/// by name.
fn names_timer(line: &str, imported: &[&str]) -> bool {
    let by_path = TIMERS
        .iter()
        .any(|timer| line.contains(&format!("tokio::time::{timer}(")));
    by_path || imported.iter().any(|timer| calls(line, timer))
}

/// Whether `line` calls `name` as a free function, not as a method or a
/// longer name.
fn calls(line: &str, name: &str) -> bool {
    let call = format!("{name}(");
    line.match_indices(&call).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        before.is_none_or(|char| !(char.is_alphanumeric() || matches!(char, '_' | '.' | ':')))
    })
}
