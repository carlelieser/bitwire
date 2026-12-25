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
    /// A torrent's files, each journaled on its own, beneath `folder`, the
    /// job's folder; its folders go last, each only once empty (A-113).
    Torrent {
        folder: PathBuf,
        files: Vec<RemovalFile>,
    },
}

impl FileWork {
    /// The target path the work is on; a torrent's folder.
    pub fn path(&self) -> &Path {
        match self {
            Self::Trash(path) | Self::Discard(path) => path,
            Self::Torrent { folder, .. } => folder,
        }
    }
}

/// One file of a torrent's removal, by its place in the job's list: its
/// ordinal is its index there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalFile {
    /// What is on disk: a finished file, or a part's own file.
    pub path: PathBuf,
    /// What the removal does with it, set when the row is written; never
    /// read from its name, which a person's file can share.
    pub action: FileAction,
    pub state: FileState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    /// The file goes to the Trash.
    Trash,
    /// The part is deleted.
    Delete,
}

/// How far a file's work got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    /// Not done yet, or done and not yet recorded: replay checks the path
    /// first.
    Pending,
    /// It went to the Trash, with the name the Trash gave it, if any, to
    /// restore it by.
    Trashed(Option<String>),
    /// It is gone and nothing can bring it back: deleted, or already gone.
    Deleted,
}
