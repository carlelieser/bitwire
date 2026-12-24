//! File work a removal owes a job it took off the list (ARCHITECTURE
//! §9.2): stored in the transaction that deletes the job and cleared once
//! the work is done, so a start finishes what a crash or a stop cut short.

use std::path::{Path, PathBuf};

use crate::ids::JobId;

/// The most rows of owed file work one start works through; the rest
/// wait for the next start, so a start's cost is bounded.
pub const MAX_STARTUP_WORK: usize = 10_000;

/// One removed job's owed file work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalWork {
    pub job: JobId,
    pub work: FileWork,
}

/// What is owed: the target path the work is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileWork {
    /// The finished file at this path goes to the Trash.
    Trash(PathBuf),
    /// The part of the file at this path is deleted.
    Discard(PathBuf),
}

impl FileWork {
    /// The target path the work is on.
    pub fn path(&self) -> &Path {
        match self {
            Self::Trash(path) | Self::Discard(path) => path,
        }
    }
}
