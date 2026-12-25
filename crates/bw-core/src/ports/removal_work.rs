//! Stored with the job's deletion and cleared once done, so a start finishes
//! what a crash or a stop cut short.

use std::path::{Path, PathBuf};

use crate::ids::JobId;

/// The rest wait for the next start, so a start's cost is bounded.
pub const MAX_STARTUP_WORK: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalWork {
    pub job: JobId,
    pub work: FileWork,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileWork {
    Trash(PathBuf),
    Discard(PathBuf),
    /// Each file journaled on its own; folders go last, each only once empty.
    Torrent {
        folder: PathBuf,
        files: Vec<RemovalFile>,
    },
}

impl FileWork {
    pub fn path(&self) -> &Path {
        match self {
            Self::Trash(path) | Self::Discard(path) => path,
            Self::Torrent { folder, .. } => folder,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemovalFile {
    pub path: PathBuf,
    /// Never read from the file's name, which a person's file can share.
    pub action: FileAction,
    pub state: FileState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    Trash,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    /// The work may be done but not recorded, so replay checks the path first.
    Pending,
    /// With the name the Trash gave it, if any, to restore it by.
    Trashed(Option<String>),
    Deleted,
}
