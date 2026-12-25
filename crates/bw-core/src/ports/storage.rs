use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use async_trait::async_trait;
use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};

/// Part files on disk: allocate, write and read at offsets, finalize by
/// atomic rename (FR-I3).
#[async_trait]
pub trait StoragePort: Send + Sync {
    /// Opens the part for `target`, creating it if missing; `size`, when
    /// known, is reserved as `preallocate` says.
    async fn prepare(
        &self,
        target: &TargetPath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError>;
    /// `prepare` for the file at `file.placed` beneath `file.folder`, as a
    /// torrent's parts open: `placed` is names joined by `/`, and a name
    /// `open_finished` refuses fails with `NotFound`. `folder` is made when
    /// missing and is opened by its path, so it may itself be a link; the
    /// folders between are made and opened one at a time, each beneath the
    /// last, and no link is followed at any of them or at the part's own
    /// name, wherever it points: one fails with `PermissionDenied` (A-67).
    /// On a failure nothing is made outside `folder`. A part is made only
    /// where its name is free; one already there that has another name
    /// too, a hard link, fails with `PartLinked`, and nothing is written
    /// (A-70). The handle is `prepare`'s for `folder/placed`.
    async fn prepare_beneath(
        &self,
        file: &Beneath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError>;
    /// Creates the part for `file` beneath its folder, as `prepare_beneath`
    /// opens it, only when it has none, writes `head` at its start, flushes
    /// the part, then flushes its folder, so both its bytes and its name
    /// survive a crash (ARCHITECTURE §6.3, "Part store"). A part already
    /// there fails with `AlreadyExists` and is left as it is, for
    /// `prepare_beneath` to open; a link fails as `prepare_beneath` says.
    async fn create_part(&self, file: &Beneath, head: Bytes) -> Result<PartHandle, StorageError>;
    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError>;
    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError>;
    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError>;
    /// How many bytes the part holds: the end of its furthest write, or
    /// more where `prepare` reserved them.
    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError>;
    /// Releases the handle and keeps the part file; `prepare` on the same
    /// target reopens it with its bytes (a paused or interrupted job).
    async fn close(&self, part: PartHandle) -> Result<(), StorageError>;
    /// Moves the part to `target` as `policy` says and releases the handle.
    /// It never replaces a file: a target taken under any policy but
    /// `Rename` fails with `AlreadyExists` and keeps the part, which
    /// `prepare` reopens as `close` leaves it. To overwrite, the engine
    /// trashes the file first.
    async fn finalize(&self, part: PartHandle, policy: ConflictPolicy) -> Result<FinalPath, StorageError>;
    async fn discard(&self, part: PartHandle) -> Result<(), StorageError>;
    /// Moves the closed part of `from` to `to`, creating `to`'s folder; does
    /// nothing when `from` has no part. Refuses with `AlreadyExists` while a
    /// part of either is open, or when `to` already has a part or a file.
    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError>;
    /// Moves a finished file to the Trash or Recycle Bin, and never deletes
    /// it outright. Fails with `NotFound` when there is no such file, and
    /// with `IsFolder` for a folder. A link is taken itself, never followed.
    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError>;
    /// Moves the file the Trash holds as `trashed` back to `file`, the name
    /// it had, making its folder again if it was deleted, and never replaces
    /// a file there: fails with `AlreadyExists` when `file` is taken, leaving
    /// the file in the Trash, and with `NotFound` when the Trash no longer
    /// holds it.
    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError>;
    /// Opens the finished file at `placed` below the job's `folder` to
    /// read, as a seeding torrent does. `placed` is names joined by `/`,
    /// as a torrent's placed paths are stored; an empty name, `.`, `..`, or
    /// a name holding `\`, `:`, or NUL fails with `NotFound`. No link is
    /// followed in any component below `folder` (`folder` itself may be
    /// one), and only a regular file opens: a link, FIFO, device, or
    /// socket fails with `NotFound`, like a missing file, without waiting
    /// on it, and a folder with `IsFolder`. A hard link is a regular file
    /// and opens. The file's size, modification time, and identity come back
    /// with the handle, as opened: the caller keeps them from an open just
    /// after it finished the file and, when any differs at a later open,
    /// rechecks the file's pieces before sending any. The identity catches
    /// a replacement that kept the size and modification time.
    /// The handle reads and closes; `write_at`, `finalize`, and `discard`
    /// refuse it with `PermissionDenied` and leave the file as it is.
    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError>;
    /// Removes the folder `folder` only when it holds nothing, never what
    /// is in it: a folder holding anything fails with `NotEmpty` and
    /// stays, and one already gone needs nothing. A link or a file at its
    /// name fails with `PermissionDenied` and stays, never followed. The
    /// Trash is never used for a folder (A-113).
    async fn remove_dir_if_empty(&self, folder: &Path) -> Result<(), StorageError>;
    /// Whether a finished file already has the name `file`; parts do not count.
    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError>;
    /// How many bytes long the part of `target` is, as a resumed job finds
    /// it; `None` when there is none.
    async fn part_size(&self, target: &TargetPath) -> Result<Option<u64>, StorageError>;
    /// Whether the name `file` is a folder, which no policy replaces. A
    /// link is not followed, so a link to a folder is not one.
    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError>;
    /// How the volume holding `folder` compares names, so two jobs never
    /// take names it holds as one. A folder that does not exist yet is
    /// judged by the nearest one above it.
    async fn name_folding(&self, folder: &Path) -> Result<NameFolding, StorageError>;
    /// Checks that `folder` is an existing folder that files can be created
    /// in. Fails with `NotFound` when it is missing or not a folder, and
    /// with `PermissionDenied` when it cannot be written.
    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError>;
    /// What the volume holding `folder` has left for this user. Fails with
    /// `NotFound` when `folder` does not exist.
    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError>;
}

/// Whether a file [`StoragePort::trash`] took can be brought back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trashed {
    /// With [`StoragePort::restore`], by this name for it, which only the
    /// storage that trashed it understands.
    Restorable(String),
    /// Not by Bitwire: the Trash did not say where it put the file.
    Final,
}

/// A finished file [`StoragePort::open_finished`] opened, and what it was
/// as it opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinishedFile {
    pub handle: PartHandle,
    pub size: u64,
    pub modified: SystemTime,
    pub identity: FileIdentity,
}

/// Which file a name held, as the platform tells files apart, with when
/// the file's metadata last changed, which a replacement cannot set back:
/// on Unix the device, inode, and change time (`st_ctime`); on Windows the
/// volume serial number, the 128-bit file id (`FILE_ID_INFO`), and
/// `FILE_BASIC_INFO.ChangeTime`, the time of the last change to the file's
/// data or metadata, which stands in for the change time. Opaque: two are
/// equal only for the same file, unchanged; kept as its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileIdentity([u8; 32]);

impl FileIdentity {
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub const fn to_bytes(self) -> [u8; 32] {
        self.0
    }
}

/// A file's place beneath a folder, as a torrent keeps where it put each
/// file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beneath {
    pub folder: PathBuf,
    /// Names joined by `/`.
    pub placed: String,
}

impl Beneath {
    pub fn new(folder: impl Into<PathBuf>, placed: impl Into<String>) -> Self {
        Self {
            folder: folder.into(),
            placed: placed.into(),
        }
    }
}

/// The names of `placed`, a path below a folder as `open_finished` takes
/// it; `None` when one is empty, `.`, `..`, or holds `\`, `:`, or NUL.
pub fn placed_names(placed: &str) -> Option<Vec<&str>> {
    let names: Vec<&str> = placed.split('/').collect();
    let is_plain = |name: &&str| {
        let is_relative = !matches!(*name, "" | "." | "..");
        is_relative && !name.contains(['\\', ':', '\0'])
    };
    names.iter().all(is_plain).then_some(names)
}

/// The room a volume has left, and the name people know it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreeSpace {
    /// The volume's label, else its mount point or drive.
    pub volume: String,
    pub available_bytes: u64,
}

/// How much a part reserves up front (`storage.preallocate`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Preallocate {
    /// Reserves the blocks where that is cheap; a sparse file on Windows,
    /// where reserving would zero-fill ahead of out-of-order writes.
    #[default]
    Auto,
    /// Reserves the blocks everywhere.
    Full,
    /// Lets the file grow as bytes arrive.
    None,
}

/// What went wrong on disk; `NoSpace` pauses jobs with `disk_full`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StorageErrorKind {
    NoSpace,
    PermissionDenied,
    NotFound,
    /// Finalize found the target taken.
    AlreadyExists,
    /// The path is a folder, which `trash` never takes.
    IsFolder,
    UnknownPart,
    /// A part reopened has another name too, a hard link, so writing it
    /// would write that file; nothing is written (A-70).
    PartLinked,
    /// A folder still holds something, so it was not removed (A-113).
    NotEmpty,
    /// A file, not a folder, is where a folder was asked for.
    NotADirectory,
    /// Reading or writing the disk failed, as a store's I/O error or full
    /// disk does (SQLite's `SQLITE_IOERR*` and `SQLITE_FULL`).
    Io,
    Other,
}

impl StorageErrorKind {
    /// The kind as text a person reads, as the API names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::NoSpace => "no_space",
            Self::PermissionDenied => "permission_denied",
            Self::NotFound => "not_found",
            Self::AlreadyExists => "already_exists",
            Self::IsFolder => "is_folder",
            Self::UnknownPart => "unknown_part",
            Self::PartLinked => "part_linked",
            Self::NotEmpty => "not_empty",
            Self::NotADirectory => "not_a_directory",
            Self::Io => "io",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageError {
    pub kind: StorageErrorKind,
    /// The storage operation that failed, such as `write_at`.
    pub operation: &'static str,
    pub path: Option<PathBuf>,
    /// Why, without the path, which is a field of its own.
    pub message: String,
}

/// A failure on disk as a client is told it: what went wrong, and the
/// name of the file without its folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StorageFault {
    pub kind: StorageErrorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl From<&StorageError> for StorageFault {
    fn from(error: &StorageError) -> Self {
        let name = error.path.as_deref().and_then(Path::file_name);
        Self {
            kind: error.kind,
            file: name.map(|name| name.to_string_lossy().into_owned()),
        }
    }
}

/// What failed and why; `kind` is a field of its own.
impl fmt::Display for StorageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} failed", self.operation)?;
        if let Some(path) = &self.path {
            write!(formatter, " for {}", path.display())?;
        }
        write!(formatter, ": {}", self.message)
    }
}

impl std::error::Error for StorageError {}
