//! The paths jobs hold, and when two of them would share one on disk
//! (ARCHITECTURE §7.5). A job holds its file and that file's part; a
//! torrent job holds its folder, with every path below it, and its part
//! store, as one set (§6.3). Paths are compared component by component,
//! each folded by `NameFolding::STRICTEST`, whatever the volume.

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
}

/// A claim with the folded keys of its path and of that path's part.
struct Held {
    claim: Claim,
    key: Vec<String>,
    part_key: Vec<String>,
}

impl Held {
    fn of(claim: Claim) -> Self {
        let path = claim.path();
        Self {
            key: key_of(path.as_path()),
            part_key: key_of(&path.part_path()),
            claim,
        }
    }

    /// Whether `self` and `other` would put two jobs on one path: one
    /// name, either one's part, or either inside the other's tree.
    fn overlaps(&self, other: &Self) -> bool {
        let is_one_name = self.key == other.key;
        let is_a_part = self.part_key == other.key || self.key == other.part_key;
        let is_below = self.has_below(&other.key) || other.has_below(&self.key);
        is_one_name || is_a_part || is_below
    }

    /// Whether the path with `key` is this tree's root or inside it.
    fn has_below(&self, key: &[String]) -> bool {
        matches!(self.claim, Claim::Tree(_)) && key.starts_with(&self.key)
    }
}

fn key_of(path: &Path) -> Vec<String> {
    NameFolding::STRICTEST.path_key(path)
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
    held: Vec<Held>,
}

impl Claims {
    pub(super) fn insert(&mut self, claims: Vec<Claim>) {
        self.held.extend(claims.into_iter().map(Held::of));
    }

    /// Gives up one claim at `target`, as a job does once its plan names
    /// its file anew; another job's claim at the same path stays.
    pub(crate) fn release(&mut self, target: &TargetPath) {
        if let Some(index) = self.held.iter().rposition(|held| held.claim.path() == target) {
            self.held.swap_remove(index);
        }
    }

    /// Whether any of `wanted` would share a path with a held claim.
    pub(super) fn holds(&self, wanted: &[Claim]) -> bool {
        let is_held = |claim: &Claim| {
            let wanted = Held::of(claim.clone());
            self.held.iter().any(|held| held.overlaps(&wanted))
        };
        wanted.iter().any(is_held)
    }

    /// The torrent folder held around `folder`, where no name is free
    /// however it is numbered.
    pub(super) fn tree_over(&self, folder: &Path) -> Option<&TargetPath> {
        let key = key_of(folder);
        let is_over = |held: &&Held| held.has_below(&key);
        self.held.iter().find(is_over).map(|held| held.claim.path())
    }
}
