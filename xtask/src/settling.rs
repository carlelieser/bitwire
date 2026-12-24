//! Test code that settles by scheduling instead of by an event: a yield
//! that hopes the woken task has run, or a manual clock moved on a runtime
//! whose threads may not have reached the sleep it wakes. Part of
//! `check-test-time`.

use std::path::Path;

use crate::test_time::Finding;

/// Test files that yield for a reason other than waiting for work to
/// settle, by path from the root.
pub const YIELDING: &[(&str, &str)] = &[
    (
        "apps/desktop/tests/it/support/mod.rs",
        "a test server yields between the pieces it writes; nothing waits on it",
    ),
    (
        "crates/bw-app/tests/it/support/wait.rs",
        "`still` yields only to see a task that never waits; `settled` then settles on paused time",
    ),
];

/// Test files that move a manual clock on a multi-thread runtime. Each
/// moves it only after the sleep it wakes shows on the clock
/// (`ManualClock::sleeping`) or after the state it waits for.
pub const MOVING_ON_THREADS: &[(&str, &str)] = &[
    (
        "crates/bw-engine/tests/it/sidecars.rs",
        "moves the clock through `Deadline`, which waits for the lookup's sleep",
    ),
    (
        "crates/bw-engine/tests/it/credentials.rs",
        "moves the clock once the job's backoff sleep shows",
    ),
];

/// The function that may loop on `yield_now`: it polls a condition the
/// test names, and ends on that event.
const CONDITION_LOOP: &str = "until";

/// Findings for one test file, from line `first` on.
pub fn check_file(relative: &Path, text: &str, first: usize) -> Vec<Finding> {
    let mut findings = Vec::new();
    if !is_listed(YIELDING, relative) {
        findings.extend(yields(relative, text, first));
    }
    if !is_listed(MOVING_ON_THREADS, relative) {
        findings.extend(moves_on_threads(relative, text, first));
    }
    findings
}

fn is_listed(list: &[(&str, &str)], relative: &Path) -> bool {
    list.iter().any(|(listed, _)| relative == Path::new(listed))
}

fn yields(relative: &Path, text: &str, first: usize) -> Vec<Finding> {
    let mut function = "";
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate().skip(first) {
        if line.trim_start().starts_with("//") {
            continue;
        }
        function = function_named(line).unwrap_or(function);
        if line.contains("yield_now") && function != CONDITION_LOOP {
            found.push(Finding {
                path: relative.to_path_buf(),
                line: index + 1,
                why: "yields to let work settle; wait on an event the code produces",
            });
        }
    }
    found
}

/// The name a line declares as a function, if it does.
fn function_named(line: &str) -> Option<&str> {
    let (_, after) = line.split_once("fn ")?;
    let end = after.find(|char: char| !char.is_alphanumeric() && char != '_');
    Some(&after[..end.unwrap_or(after.len())])
}

fn moves_on_threads(relative: &Path, text: &str, first: usize) -> Vec<Finding> {
    let code = || {
        let lines = text.lines().enumerate().skip(first);
        lines.filter(|(_, line)| !line.trim_start().starts_with("//"))
    };
    let is_threaded = code().any(|(_, line)| line.contains("flavor = \"multi_thread\""));
    let is_moved = |line: &str| line.contains(".advance(") || line.contains(".advance_to(");
    if !is_threaded {
        return Vec::new();
    }
    code()
        .filter(|(_, line)| is_moved(line))
        .map(|(index, _)| Finding {
            path: relative.to_path_buf(),
            line: index + 1,
            why: "moves a manual clock on a multi-thread runtime; list the file with its reason",
        })
        .collect()
}
