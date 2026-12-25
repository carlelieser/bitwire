//! Paths a download is written to (ARCHITECTURE §6.1).

use std::fmt;
use std::path::{Component, Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use unicase::UniCase;
use unicode_normalization::UnicodeNormalization;

use crate::filename::{MAX_NAME_BYTES, cut_to};

/// The extension of the part file a target is written to before finalize.
pub const PART_EXTENSION: &str = "bwpart";

/// Why a path cannot be a download target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathErrorKind {
    NotAbsolute,
    /// Contains `.` or `..`.
    NotNormal,
    NoFileName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathError {
    pub path: PathBuf,
    pub kind: PathErrorKind,
}

impl PathError {
    /// What is wrong with the path, without the path.
    pub fn reason(&self) -> &'static str {
        match self.kind {
            PathErrorKind::NotAbsolute => "is not absolute",
            PathErrorKind::NotNormal => "contains `.` or `..`",
            PathErrorKind::NoFileName => "has no file name",
        }
    }
}

impl fmt::Display for PathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid target path {}: {}",
            self.path.display(),
            self.reason()
        )
    }
}

impl std::error::Error for PathError {}

/// An absolute path, free of `.` and `..`, where a resource will be
/// finalized. File names from servers must pass the sanitizer before they
/// are joined into one (NFR-S5).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TargetPath(PathBuf);

impl TargetPath {
    pub fn new(path: PathBuf) -> Result<Self, PathError> {
        let kind = if !path.is_absolute() {
            Some(PathErrorKind::NotAbsolute)
        } else if path
            .components()
            .any(|part| matches!(part, Component::CurDir | Component::ParentDir))
        {
            Some(PathErrorKind::NotNormal)
        } else if path.file_name().is_none() {
            Some(PathErrorKind::NoFileName)
        } else {
            None
        };
        match kind {
            Some(kind) => Err(PathError { path, kind }),
            None => Ok(Self(path)),
        }
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }

    /// `<target>.bwpart`, beside the target, where its bytes are written
    /// until finalize.
    pub fn part_path(&self) -> PathBuf {
        let mut name = self.0.file_name().unwrap_or_default().to_owned();
        name.push(".");
        name.push(PART_EXTENSION);
        self.0.with_file_name(name)
    }
}

/// How a volume compares file names (ARCHITECTURE §7.5): two names are one
/// name there when their [`NameFolding::key`]s are equal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct NameFolding {
    /// `Report.pdf` and `report.pdf` are one name.
    pub is_case_insensitive: bool,
    /// The composed and decomposed forms of a name, such as `é` as one code
    /// point or as `e` and a combining accent, are one name.
    pub is_normalization_insensitive: bool,
}

impl NameFolding {
    /// The coarsest folding, for names whose volume is not known (a
    /// category's default folder): case and normalization both ignored, so
    /// it joins every pair NTFS or APFS holds as one.
    pub const STRICTEST: Self = Self {
        is_case_insensitive: true,
        is_normalization_insensitive: true,
    };

    /// The form of `name` that every name the volume holds as the same one
    /// shares. Ignoring case, it is at least as coarse as both NTFS, which
    /// upper-cases each character alone (`ı` and `i` are both `I`), and
    /// APFS, which applies full Unicode case folding (`ß` is `ss`, final
    /// `ς` is `σ`): each character is upper-cased alone, then the whole is
    /// folded.
    pub fn key(self, name: &str) -> String {
        if name.is_ascii() {
            return self.ascii_key(name);
        }
        let decomposed: String = if self.is_normalization_insensitive {
            name.nfd().collect()
        } else {
            name.to_owned()
        };
        let cased = if self.is_case_insensitive {
            decomposed.chars().map(upper_alone).map(folded).collect()
        } else {
            decomposed
        };
        if self.is_normalization_insensitive {
            cased.nfc().collect()
        } else {
            cased
        }
    }

    /// An ASCII name's key: it has no other Unicode form, and folding it
    /// is lowering it.
    fn ascii_key(self, name: &str) -> String {
        if self.is_case_insensitive {
            name.to_ascii_lowercase()
        } else {
            name.to_owned()
        }
    }

    /// The [`NameFolding::key`] of each component of `path`, so two paths
    /// are one where their keys are equal, and one is inside the other
    /// where its keys begin with the other's.
    pub fn path_key(self, path: &Path) -> Vec<String> {
        let key = |component: std::path::Component<'_>| self.key(&component.as_os_str().to_string_lossy());
        path.components().map(key).collect()
    }

    /// Whether `one` and `other` name the same entry of one folder.
    pub fn is_same(self, one: &Path, other: &Path) -> bool {
        let key = |path: &Path| path.file_name().map(|name| self.key(&name.to_string_lossy()));
        one.parent() == other.parent() && key(one) == key(other)
    }
}

/// `character`'s upper case when that is one character, else itself.
fn upper_alone(character: char) -> char {
    let mut upper = character.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(alone), None) => alone,
        _ => character,
    }
}

/// `character`'s full Unicode case folding. `unicase` 2.9 gives a fold of
/// three characters in the wrong order (`ﬃ` as `iff`), and lowering the
/// upper case gives every such fold, so those take that path.
fn folded(character: char) -> String {
    let mut buffer = [0; 4];
    let folded = UniCase::unicode(&*character.encode_utf8(&mut buffer)).to_folded_case();
    if folded.chars().nth(2).is_some() {
        character.to_uppercase().flat_map(char::to_lowercase).collect()
    } else {
        folded
    }
}

/// An open part file, issued by `StoragePort::prepare`, or a finished file
/// opened to read by `StoragePort::open_finished`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PartHandle(u64);

impl PartHandle {
    pub fn new(id: u64) -> Self {
        Self(id)
    }

    pub fn id(self) -> u64 {
        self.0
    }
}

/// Where a resource ended up; differs from its target under [`ConflictPolicy::Rename`].
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FinalPath(PathBuf);

impl FinalPath {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// What a job does when a file already has its name (`storage.conflict`,
/// FEATURES F-4.2). Two jobs never share a name under any policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    /// Takes the first free name of `name (1).ext`, `name (2).ext`, ...
    #[default]
    Rename,
    /// Replaces the file once the download is complete and verified.
    Overwrite,
    /// Keeps the file and fails with `file_exists` before fetching anything.
    Skip,
    /// Downloads, then keeps the file and fails with `file_exists`; the
    /// part stays, so a retry once the name is free, or after a rename,
    /// places it without fetching it again.
    Fail,
}

/// The `n`th rename candidate under [`ConflictPolicy::Rename`]:
/// `file.iso` becomes `file (n).iso`, and `archive.tar.gz` becomes
/// `archive (n).tar.gz`. The stem gives up bytes to keep the name within
/// the sanitizer's cap.
pub fn numbered(target: &Path, n: u32) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let split_at = name
        .char_indices()
        .skip(1)
        .find(|&(_, character)| character == '.')
        .map_or(name.len(), |(index, _)| index);
    let (stem, extension) = name.split_at(split_at);
    let suffix = format!(" ({n}){extension}");
    let room = MAX_NAME_BYTES.saturating_sub(suffix.len());
    target.with_file_name(format!("{}{suffix}", cut_to(stem, room)))
}
