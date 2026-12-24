//! Opening a finished file to read, as a seeding torrent does: only a
//! regular file below the job's folder, reached without following a link
//! in any component, since a link could lead out of the folder.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use bw_core::ports::{FileIdentity, StorageError, StorageErrorKind, placed_names};

#[cfg(unix)]
use self::unix::{identity, open_below};
#[cfg(windows)]
use self::windows::{identity, open_below};
use crate::io::storage_error;
use crate::parts::OpenPart;
use crate::writer::Queue;

const OPERATION: &str = "open_finished";

/// What stopped the walk to a regular file.
#[derive(Debug)]
enum Refusal {
    Link,
    Folder,
    /// A FIFO, device, socket, or a file where a folder was due.
    NotAFile,
    /// The name pointed at another file once opened.
    #[cfg(unix)]
    Changed,
    Failed(io::Error),
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

impl Refusal {
    fn error(self, target: &Path) -> StorageError {
        let (kind, message) = match self {
            Self::Link => (StorageErrorKind::NotFound, "a link is not followed"),
            Self::Folder => (StorageErrorKind::IsFolder, "a folder is not a file"),
            Self::NotAFile => (StorageErrorKind::NotFound, "only a regular file is opened"),
            #[cfg(unix)]
            Self::Changed => (StorageErrorKind::NotFound, "the file changed as it opened"),
            Self::Failed(error) => return storage_error(OPERATION, target, &error),
        };
        refused(target, kind, message)
    }
}

/// What `open_finished` found the file to be as it opened.
pub(crate) struct Opened {
    pub part: OpenPart,
    pub size: u64,
    pub modified: SystemTime,
    pub identity: FileIdentity,
}

/// The file at `placed` below `folder`, with what it was as opened.
pub(crate) fn open_finished(folder: &Path, placed: &str) -> Result<Opened, StorageError> {
    let target = folder.join(placed);
    let names = placed_names(placed)
        .ok_or_else(|| refused(&target, StorageErrorKind::NotFound, "not a path below the folder"))?;
    let file = open_below(folder, &names).map_err(|refusal| refusal.error(&target))?;
    let failed = |error: io::Error| storage_error(OPERATION, &target, &error);
    let metadata = file.metadata().map_err(failed)?;
    let modified = metadata.modified().map_err(failed)?;
    let identity = identity(&file).map_err(failed)?;
    let part = OpenPart {
        queue: Arc::new(Queue::new(target.clone(), file)),
        target,
        is_finished: true,
    };
    Ok(Opened {
        part,
        size: metadata.len(),
        modified,
        identity,
    })
}

/// Four platform values as one identity.
fn packed(values: [u64; 4]) -> FileIdentity {
    let mut bytes = [0; 32];
    for (chunk, value) in bytes.chunks_exact_mut(8).zip(values) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    FileIdentity::from_bytes(bytes)
}

/// The refusal of a write, finalize, or discard of a finished file's handle.
pub(crate) fn read_only(operation: &'static str, target: &Path) -> StorageError {
    StorageError {
        kind: StorageErrorKind::PermissionDenied,
        operation,
        path: Some(target.to_owned()),
        message: "a finished file opened for seeding is only read".to_owned(),
    }
}

fn refused(target: &Path, kind: StorageErrorKind, message: &str) -> StorageError {
    StorageError {
        kind,
        operation: OPERATION,
        path: Some(target.to_owned()),
        message: message.to_owned(),
    }
}
