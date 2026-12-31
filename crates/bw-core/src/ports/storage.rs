use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use async_trait::async_trait;
use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::path::{ConflictPolicy, FinalPath, NameFolding, PartHandle, TargetPath};

#[async_trait]
pub trait StoragePort: Send + Sync {
    async fn prepare(
        &self,
        target: &TargetPath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError>;
    /// Follows no link below `folder` and refuses a hard-linked part, so a
    /// torrent never writes outside its folder.
    async fn prepare_beneath(
        &self,
        file: &Beneath,
        size: Option<u64>,
        preallocate: Preallocate,
    ) -> Result<PartHandle, StorageError>;
    /// Flushes the part and its folder, so its bytes and its name survive a crash.
    async fn create_part(&self, file: &Beneath, head: Bytes) -> Result<PartHandle, StorageError>;
    async fn write_at(&self, part: &PartHandle, offset: u64, data: Bytes) -> Result<(), StorageError>;
    async fn read_at(&self, part: &PartHandle, range: Range<u64>) -> Result<Bytes, StorageError>;
    async fn flush(&self, part: &PartHandle) -> Result<(), StorageError>;
    async fn size(&self, part: &PartHandle) -> Result<u64, StorageError>;
    async fn close(&self, part: PartHandle) -> Result<(), StorageError>;
    /// Never replaces a file; to overwrite, the engine trashes it first.
    async fn finalize(
        &self,
        part: PartHandle,
        policy: ConflictPolicy,
        origin: OriginMark,
    ) -> Result<FinalPath, StorageError>;
    async fn discard(&self, part: PartHandle) -> Result<(), StorageError>;
    async fn relocate(&self, from: &TargetPath, to: &TargetPath) -> Result<(), StorageError>;
    /// Never deletes outright; a link is taken itself, never followed.
    async fn trash(&self, file: &TargetPath) -> Result<Trashed, StorageError>;
    /// Never replaces a file at `file`.
    async fn restore(&self, trashed: &str, file: &TargetPath) -> Result<(), StorageError>;
    /// Follows no link below `folder`. The size, modification time, and
    /// identity let a later open tell a replaced file and recheck its pieces.
    async fn open_finished(&self, folder: &Path, placed: &str) -> Result<FinishedFile, StorageError>;
    /// Never removes what is in it or follows a link, and never uses the Trash.
    async fn remove_dir_if_empty(&self, folder: &Path) -> Result<(), StorageError>;
    async fn exists(&self, file: &TargetPath) -> Result<bool, StorageError>;
    async fn part_size(&self, target: &TargetPath) -> Result<Option<u64>, StorageError>;
    /// A link is not followed, so a link to a folder is not one.
    async fn is_folder(&self, file: &TargetPath) -> Result<bool, StorageError>;
    /// So two jobs never take names the volume holds as one.
    async fn name_folding(&self, folder: &Path) -> Result<NameFolding, StorageError>;
    async fn check_folder(&self, folder: &Path) -> Result<(), StorageError>;
    async fn free_space(&self, folder: &Path) -> Result<FreeSpace, StorageError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trashed {
    /// A name only the storage that trashed it understands.
    Restorable(String),
    /// Not by Bitwire: the Trash did not say where it put the file.
    Final,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinishedFile {
    pub handle: PartHandle,
    pub size: u64,
    pub modified: SystemTime,
    pub identity: FileIdentity,
}

/// Includes the metadata change time, which a replacement cannot set back.
/// Opaque: equal only for the same file, unchanged.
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beneath {
    pub folder: PathBuf,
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

pub fn placed_names(placed: &str) -> Option<Vec<&str>> {
    let names: Vec<&str> = placed.split('/').collect();
    let is_plain = |name: &&str| {
        let is_relative = !matches!(*name, "" | "." | "..");
        is_relative && !name.contains(['\\', ':', '\0'])
    };
    names.iter().all(is_plain).then_some(names)
}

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

/// Where a finished file came from, for the OS origin marker (NFR-S6).
/// `NoLink` marks the file without recording a URL, for private jobs
/// and for files with no single URL origin, such as torrent files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OriginMark {
    Url(String),
    NoLink,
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
    /// Reading or writing the disk failed, as a store's I/O error does
    /// (SQLite's `SQLITE_IOERR*`); a full disk is `NoSpace`.
    Io,
    Other,
}

impl StorageErrorKind {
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
    pub operation: &'static str,
    pub path: Option<PathBuf>,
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
