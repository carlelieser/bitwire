//! Moving a finished part file to its final path without clobbering
//! (ARCHITECTURE §7.5).

use std::io;
use std::path::{Path, PathBuf};

use bw_core::path::{ConflictPolicy, numbered};

/// Moves `part` to `target`, or under `Rename` to the first free numbered
/// name beside it. Returns where the file ended up.
pub(crate) fn place(part: &Path, target: &Path, policy: ConflictPolicy) -> io::Result<PathBuf> {
    if policy == ConflictPolicy::Overwrite {
        std::fs::rename(part, target)?;
        return Ok(target.to_owned());
    }
    match move_if_free(part, target) {
        Err(error) if is_taken(&error) && policy == ConflictPolicy::Rename => rename_numbered(part, target),
        outcome => outcome.map(|()| target.to_owned()),
    }
}

fn rename_numbered(part: &Path, target: &Path) -> io::Result<PathBuf> {
    for n in 1.. {
        let candidate = numbered(target, n);
        match move_if_free(part, &candidate) {
            Err(error) if is_taken(&error) => continue,
            outcome => return outcome.map(|()| candidate),
        }
    }
    unreachable!("the numbered names are unbounded")
}

fn is_taken(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::AlreadyExists
}

/// A move that fails with `AlreadyExists` instead of replacing `to`: the
/// hard link is created atomically only when `to` is free.
fn move_if_free(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::hard_link(from, to)?;
    std::fs::remove_file(from)
}
