//! The paths jobs hold, and when two of them would share one on disk
//! (ARCHITECTURE §7.5). A job holds its file and that file's part; a
//! torrent job holds its folder, with every path below it, and its part
//! store, as one set (§6.3).

use std::path::Path;

use bw_core::path::{NameFolding, TargetPath};
use bw_core::ports::JobRecord;

use crate::AppError;

/// The extension of a torrent job's part store, beside its folder.
const PART_STORE_EXTENSION: &str = "parts";

/// One path a job holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Claim {
    /// A file and its part.
    File(TargetPath),
    /// A torrent job's folder (or single file) and every path below it.
    Tree(TargetPath),
}

impl Claim {
    pub(super) fn path(&self) -> &TargetPath {
        match self {
            Self::File(path) | Self::Tree(path) => path,
        }
    }

    /// Whether `self` and `other` would put two jobs on one path.
    fn overlaps(&self, other: &Self, folding: NameFolding) -> bool {
        let (one, two) = (self.path(), other.path());
        let is_below_one = self.has_below(two.as_path(), folding);
        let is_below_two = other.has_below(one.as_path(), folding);
        files_overlap(one, two, folding) || is_below_one || is_below_two
    }

    /// Whether `path` is inside a tree this claims.
    fn has_below(&self, path: &Path, folding: NameFolding) -> bool {
        matches!(self, Self::Tree(root) if is_within(path, root.as_path(), folding))
    }
}

/// Whether a torrent job holds the tree at its name: its input is a
/// torrent's link.
pub(crate) fn is_torrent(job: &JobRecord) -> bool {
    matches!(job.input, bw_core::locator::Locator::Magnet(_))
}

/// What a job with its name at `target` holds.
pub(crate) fn claims_at(target: &TargetPath, job: &JobRecord) -> Result<Vec<Claim>, AppError> {
    if !is_torrent(job) {
        return Ok(vec![Claim::File(target.clone())]);
    }
    Ok(vec![
        Claim::Tree(target.clone()),
        Claim::File(part_store_of(target)?),
    ])
}

/// A torrent job's part store, beside the folder (or file) at `root`.
pub(crate) fn part_store_of(root: &TargetPath) -> Result<TargetPath, AppError> {
    let mut name = root.as_path().file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(PART_STORE_EXTENSION);
    TargetPath::new(root.as_path().with_file_name(name)).map_err(AppError::from)
}

/// The paths jobs hold.
#[derive(Default)]
pub(crate) struct Claims {
    held: Vec<Claim>,
}

impl Claims {
    pub(super) fn insert(&mut self, claims: Vec<Claim>) {
        self.held.extend(claims);
    }

    /// Gives up the claims at `target`, as a job does once its plan names
    /// its file anew.
    pub(crate) fn release(&mut self, target: &TargetPath) {
        self.held.retain(|held| held.path() != target);
    }

    /// Whether any of `wanted` would share a path with a held claim, as
    /// `folding` compares names.
    pub(super) fn holds(&self, wanted: &[Claim], folding: NameFolding) -> bool {
        let is_held = |claim: &Claim| self.held.iter().any(|held| held.overlaps(claim, folding));
        wanted.iter().any(is_held)
    }

    /// The torrent folder held around `folder`, where no name is free
    /// however it is numbered.
    pub(super) fn tree_over(&self, folder: &Path, folding: NameFolding) -> Option<&TargetPath> {
        let is_over = |held: &&Claim| held.has_below(folder, folding);
        self.held.iter().find(is_over).map(Claim::path)
    }
}

/// Whether `held` and `target`, or either one's part, are one name.
fn files_overlap(held: &TargetPath, target: &TargetPath, folding: NameFolding) -> bool {
    let is_its_part = folding.is_same(&held.part_path(), target.as_path());
    folding.is_same(held.as_path(), target.as_path())
        || is_its_part
        || folding.is_same(held.as_path(), &target.part_path())
}

/// Whether `path` is `root` or below it.
fn is_within(path: &Path, root: &Path, folding: NameFolding) -> bool {
    path.ancestors().any(|ancestor| folding.is_same(ancestor, root))
}

/// The target of a torrent's file placed at `placed`, a `/`-joined path
/// below `folder`.
pub(crate) fn placed_at(folder: &Path, placed: &str) -> Result<TargetPath, AppError> {
    let path = placed
        .split('/')
        .fold(folder.to_path_buf(), |path, part| path.join(part));
    TargetPath::new(path).map_err(AppError::from)
}
