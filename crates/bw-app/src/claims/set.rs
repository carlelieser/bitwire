//! The paths jobs hold, and when two of them would share one on disk
//! (ARCHITECTURE §7.5). A job holds its file and that file's part; a
//! torrent job holds its folder, with every path below it, and its part
//! store, as one set (§6.3). Paths are compared component by component,
//! each folded by `NameFolding::STRICTEST`, whatever the volume.

use std::collections::HashMap;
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

/// The paths jobs hold. A path holds its part's name too, so no job's
/// file lands on another's part, nor its part on another's file. The keys
/// are counted in maps, so a look-up of a name compares against no path
/// but the trees.
#[derive(Default)]
pub(crate) struct Claims {
    held: Vec<Held>,
    /// How many held paths have each key, and each part's key.
    names: HashMap<Vec<String>, usize>,
    parts: HashMap<Vec<String>, usize>,
}

impl Claims {
    pub(crate) fn insert(&mut self, claims: Vec<Claim>) {
        for held in claims.into_iter().map(Held::of) {
            *self.names.entry(held.key.clone()).or_default() += 1;
            *self.parts.entry(held.part_key.clone()).or_default() += 1;
            self.held.push(held);
        }
    }

    /// Gives up one claim at `target`, as a job does once its plan names
    /// its file anew; another job's claim at the same path stays.
    pub(crate) fn release(&mut self, target: &TargetPath) {
        if let Some(index) = self.held.iter().rposition(|held| held.claim.path() == target) {
            let held = self.held.swap_remove(index);
            forget(&mut self.names, &held.key);
            forget(&mut self.parts, &held.part_key);
        }
    }

    /// Whether any of `wanted` would share a path with a held claim: one
    /// name, either one's part, or either inside the other's tree.
    pub(crate) fn holds(&self, wanted: &[Claim]) -> bool {
        wanted.iter().any(|claim| {
            let wanted = Held::of(claim.clone());
            self.holds_name(&wanted) || self.is_in_tree(&wanted) || self.is_below(&wanted)
        })
    }

    fn holds_name(&self, wanted: &Held) -> bool {
        let is_held = self.names.contains_key(&wanted.key) || self.parts.contains_key(&wanted.key);
        is_held || self.names.contains_key(&wanted.part_key)
    }

    fn is_in_tree(&self, wanted: &Held) -> bool {
        self.trees().any(|tree| tree.has_below(&wanted.key))
    }

    /// Whether a held path lies in the tree `wanted` is.
    fn is_below(&self, wanted: &Held) -> bool {
        matches!(wanted.claim, Claim::Tree(_)) && self.held.iter().any(|held| wanted.has_below(&held.key))
    }

    fn trees(&self) -> impl Iterator<Item = &Held> {
        self.held.iter().filter(|held| matches!(held.claim, Claim::Tree(_)))
    }

    /// The torrent folder held around `folder`, where no name is free
    /// however it is numbered.
    pub(super) fn tree_over(&self, folder: &Path) -> Option<&TargetPath> {
        let key = key_of(folder);
        self.trees()
            .find(|tree| tree.has_below(&key))
            .map(|tree| tree.claim.path())
    }
}

fn forget(keys: &mut HashMap<Vec<String>, usize>, key: &[String]) {
    if let Some(count) = keys.get_mut(key) {
        *count -= 1;
        if *count == 0 {
            keys.remove(key);
        }
    }
}
