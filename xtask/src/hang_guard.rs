//! A clock read a test keeps only to bound a real wait that no clock the
//! test owns moves, such as a real signal (#624). Its line carries
//! [`MARKER`] and a reason, and the workspace holds at most [`CAP`] of them.

use std::path::PathBuf;

use crate::test_time::Finding;

/// What a hang guard's line carries, then its reason and `)`.
const MARKER: &str = "// test-time: hang-guard (";
/// The most hang guards the workspace may hold.
const CAP: usize = 3;

/// Whether `line` carries [`MARKER`] with a reason that is not empty.
pub fn is_marked(line: &str) -> bool {
    let Some((_, rest)) = line.split_once(MARKER) else {
        return false;
    };
    let reason = rest.rsplit_once(')').map(|(reason, _)| reason.trim());
    reason.is_some_and(|reason| !reason.is_empty())
}

/// The lines of `text` from `first` on that carry a hang guard, by number.
pub fn marked_lines(text: &str, first: usize) -> impl Iterator<Item = usize> {
    let lines = text.lines().enumerate().skip(first);
    lines
        .filter(|(_, line)| is_marked(line))
        .map(|(index, _)| index + 1)
}

/// A finding for each hang guard past the [`CAP`]th, in path and line order.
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
