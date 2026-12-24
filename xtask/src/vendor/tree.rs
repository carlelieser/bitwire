//! The manifest of an unpacked source tree: one line per file, sorted by
//! path, `<SHA-256> <bytes> <path>`, paths relative and joined with `/`.
//! `cargo xtask vendor-torrent` writes it beside the tree, and the torrent
//! adapter's build script compiles this same file to check the tree against
//! the manifest's pinned SHA-256 (`tree_sha256` in `vendor/sources.toml`).
//! It needs only std and `sha2`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

/// The manifest of a tree, as text.
#[derive(Debug, PartialEq, Eq)]
pub struct Manifest {
    text: String,
}

/// Why a tree is not the pinned one, naming the file where that is known.
#[derive(Debug, PartialEq, Eq)]
pub enum TreeError {
    Unreadable {
        path: PathBuf,
        reason: String,
    },
    /// A link, a device, or a name the manifest cannot hold.
    NotPlain {
        path: PathBuf,
    },
    /// The tree differs and no pinned manifest beside it says where.
    NoManifest {
        path: PathBuf,
    },
    Missing {
        path: String,
    },
    Extra {
        path: String,
    },
    Changed {
        path: String,
    },
}

impl Manifest {
    /// The manifest of every file below `folder`; folders are not listed.
    pub fn of(folder: &Path) -> Result<Self, TreeError> {
        let mut lines = Vec::new();
        let mut pending = vec![(folder.to_path_buf(), String::new())];
        while let Some((path, relative)) = pending.pop() {
            let entries = fs::read_dir(&path).map_err(|error| unreadable(&path, &error))?;
            for entry in entries {
                let entry = entry.map_err(|error| unreadable(&path, &error))?;
                let child = entry_name(&entry.path(), &relative)?;
                pending.extend(add_entry(&entry.path(), child, &mut lines)?);
            }
        }
        lines.sort();
        let text = lines
            .iter()
            .map(|(path, line)| format!("{line} {path}\n"))
            .collect();
        Ok(Self { text })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn sha256(&self) -> String {
        hex(&Sha256::digest(self.text.as_bytes()))
    }
}

/// Checks that `folder` is the tree whose manifest has SHA-256 `pinned`.
/// When it is not, the manifest recorded at `recorded`, if it is the pinned
/// one, names the first file that is missing, extra, or changed.
pub fn check(folder: &Path, recorded: &Path, pinned: &str) -> Result<(), TreeError> {
    let actual = Manifest::of(folder)?;
    if actual.sha256() == pinned {
        return Ok(());
    }
    let no_manifest = || TreeError::NoManifest {
        path: recorded.to_path_buf(),
    };
    let text = fs::read_to_string(recorded).map_err(|_| no_manifest())?;
    let expected = Manifest { text };
    if expected.sha256() != pinned {
        return Err(no_manifest());
    }
    Err(first_difference(&expected, &actual).unwrap_or_else(no_manifest))
}

type Lines<'a> = BTreeMap<&'a str, &'a str>;

fn first_difference(expected: &Manifest, actual: &Manifest) -> Option<TreeError> {
    let expected = by_path(expected);
    let actual = by_path(actual);
    let paths: BTreeSet<&str> = expected.keys().chain(actual.keys()).copied().collect();
    paths.into_iter().find_map(|path| {
        let path_owned = path.to_owned();
        match (expected.get(path), actual.get(path)) {
            (Some(_), None) => Some(TreeError::Missing { path: path_owned }),
            (None, Some(_)) => Some(TreeError::Extra { path: path_owned }),
            (Some(want), Some(have)) if want != have => Some(TreeError::Changed { path: path_owned }),
            _ => None,
        }
    })
}

fn by_path(manifest: &Manifest) -> Lines<'_> {
    manifest
        .text()
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, ' ');
            let sum = fields.next()?;
            let bytes = fields.next()?;
            Some((fields.next()?, &line[..sum.len() + 1 + bytes.len()]))
        })
        .collect()
}

/// The relative path of `path` below `parent`, refused when the manifest
/// could not hold it.
fn entry_name(path: &Path, parent: &str) -> Result<String, TreeError> {
    let not_plain = || TreeError::NotPlain {
        path: path.to_path_buf(),
    };
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(not_plain)?;
    let is_holdable = !name.contains(['\n', '\r', '\\']);
    if !is_holdable {
        return Err(not_plain());
    }
    Ok(if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    })
}

/// Adds a file's line, or returns a folder to walk; refuses anything else.
fn add_entry(
    path: &Path,
    relative: String,
    lines: &mut Vec<(String, String)>,
) -> Result<Option<(PathBuf, String)>, TreeError> {
    let kind = fs::symlink_metadata(path)
        .map_err(|error| unreadable(path, &error))?
        .file_type();
    if kind.is_dir() {
        return Ok(Some((path.to_path_buf(), relative)));
    }
    if !kind.is_file() {
        return Err(TreeError::NotPlain {
            path: path.to_path_buf(),
        });
    }
    let file = File::open(path).map_err(|error| unreadable(path, &error))?;
    let (sum, bytes) = hash(file).map_err(|error| unreadable(path, &error))?;
    lines.push((relative, format!("{sum} {bytes}")));
    Ok(None)
}

fn hash(mut reader: impl Read) -> io::Result<(String, u64)> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    let mut total = 0;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            return Ok((hex(&hasher.finalize()), total));
        }
        hasher.update(&buffer[..read]);
        total += read as u64;
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unreadable(path: &Path, error: &io::Error) -> TreeError {
    TreeError::Unreadable {
        path: path.to_path_buf(),
        reason: error.to_string(),
    }
}

impl fmt::Display for TreeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { path, reason } => write!(formatter, "read {}: {reason}", path.display()),
            Self::NotPlain { path } => {
                write!(formatter, "{} is not a plain file or folder", path.display())
            }
            Self::NoManifest { path } => write!(
                formatter,
                "the tree is not the pinned one, and {} is not its pinned manifest",
                path.display()
            ),
            Self::Missing { path } => write!(formatter, "{path} is missing from the pinned tree"),
            Self::Extra { path } => write!(formatter, "{path} is not in the pinned tree"),
            Self::Changed { path } => write!(formatter, "{path} differs from the pinned tree"),
        }
    }
}
