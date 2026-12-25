//! A clock read a test keeps only to bound a real wait that no clock the
//! test owns moves, such as a real signal (#624).

use std::path::PathBuf;

use crate::test_time::Finding;

/// What a hang guard's line carries, then its reason and `)`.
const MARKER: &str = "// test-time: hang-guard (";
/// The most hang guards the workspace may hold.
const CAP: usize = 3;

pub fn is_marked(line: &str) -> bool {
    let Some((_, rest)) = line.split_once(MARKER) else {
        return false;
    };
    let reason = rest.rsplit_once(')').map(|(reason, _)| reason.trim());
    reason.is_some_and(|reason| !reason.is_empty())
}

pub fn marked_lines(text: &str, first: usize) -> impl Iterator<Item = usize> {
    let lines = text.lines().enumerate().skip(first);
    lines
        .filter(|(_, line)| is_marked(line))
        .map(|(index, _)| index + 1)
}

pub fn past_cap(mut marked: Vec<(PathBuf, usize)>) -> Vec<Finding> {
    marked.sort();
    let past = marked.into_iter().skip(CAP);
    past.map(|(path, line)| Finding {
        path,
        line,
        why: "a hang guard past the workspace's cap of 3",
    })
    .collect()
}
