//! Library code of test-support crates waits on the injected clock, a
//! gate, or an event, never on real time: it names no Tokio timer, no
//! sleep, and no clock read. Part of `check-test-time`.

use std::path::Path;

use crate::test_time::Finding;

/// Test-support crates whose library code is checked, by folder from the root.
pub const SUPPORT_LIBRARIES: &[&str] = &["crates/bw-testkit/src"];

/// What library code of those crates may not name.
const REAL_TIME: &[&str] = &[
    "tokio::time",
    "thread::sleep",
    "Instant::now",
    "SystemTime::now",
    "now_utc",
];

pub fn is_support_library(relative: &Path) -> bool {
    SUPPORT_LIBRARIES
        .iter()
        .any(|folder| relative.starts_with(folder))
}

/// Findings for one library file: every line that names real time.
pub fn check_file(relative: &Path, text: &str) -> Vec<Finding> {
    let code = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with("//"));
    code.filter(|(_, line)| REAL_TIME.iter().any(|name| line.contains(name)))
        .map(|(index, _)| Finding {
            path: relative.to_path_buf(),
            line: index + 1,
            why: "test-support library code waits on or reads real time; use the injected clock or an event",
        })
        .collect()
}
