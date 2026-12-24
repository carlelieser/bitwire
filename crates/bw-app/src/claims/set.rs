//! The paths jobs hold, and when two of them would share one on disk
//! (ARCHITECTURE §7.5). A job holds its file and that file's part; a
//! torrent job holds its folder, with every path below it, and its part
//! store, as one set (§6.3).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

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

/// The paths jobs hold. A path holds its part's name too, so no job's
/// file lands on another's part, nor its part on another's file.
#[derive(Default)]
pub(crate) struct Claims {
    /// Every claim's path: the files and the trees' roots.
    targets: Vec<TargetPath>,
    trees: Vec<TargetPath>,
    /// The paths' names as each folding asked about compares them, so a
    /// look-up does not compare against every path.
    indexes: HashMap<NameFolding, Folded>,
}

impl Claims {
    pub(crate) fn insert(&mut self, claims: Vec<Claim>) {
        for claim in claims {
            if let Claim::Tree(root) = &claim {
                self.trees.push(root.clone());
            }
            let target = claim.path().clone();
            for (folding, index) in &mut self.indexes {
                index.insert(&target, *folding);
            }
            self.targets.push(target);
        }
    }

    /// Gives up one claim at `target`, as a job does once its plan names
    /// its file anew.
    pub(crate) fn release(&mut self, target: &TargetPath) {
        if let Some(index) = self.trees.iter().position(|root| root == target) {
            self.trees.swap_remove(index);
        }
        if let Some(index) = self.targets.iter().position(|held| held == target) {
            let held = self.targets.swap_remove(index);
            for (folding, index) in &mut self.indexes {
                index.remove(&held, *folding);
            }
        }
    }

    /// Whether any of `wanted` would share a path with a held claim, as
    /// `folding` compares names: one name, or a path in the other's tree.
    pub(crate) fn holds(&mut self, wanted: &[Claim], folding: NameFolding) -> bool {
        wanted.iter().any(|claim| {
            let path = claim.path();
            let is_in_tree = self.tree_over(path.as_path(), folding).is_some();
            self.holds_name(path, folding) || is_in_tree || self.is_below(claim, folding)
        })
    }

    /// Whether a held path lies in the tree `claim` wants.
    fn is_below(&self, claim: &Claim, folding: NameFolding) -> bool {
        let is_below = |held: &TargetPath| claim.has_below(held.as_path(), folding);
        self.targets.iter().any(is_below)
    }

    /// Whether `target`, or its part, is a name a held path or its part
    /// has, as `folding` compares names.
    fn holds_name(&mut self, target: &TargetPath, folding: NameFolding) -> bool {
        let targets = &self.targets;
        let index = self
            .indexes
            .entry(folding)
            .or_insert_with(|| Folded::of(targets, folding));
        let own = folded(target.as_path(), folding);
        let is_held = index.names.contains_key(&own) || index.parts.contains_key(&own);
        is_held || index.names.contains_key(&folded(&target.part_path(), folding))
    }

    /// The torrent folder held around `folder`, where no name is free
    /// however it is numbered.
    pub(super) fn tree_over(&self, folder: &Path, folding: NameFolding) -> Option<&TargetPath> {
        let is_over = |root: &&TargetPath| is_within(folder, root.as_path(), folding);
        self.trees.iter().find(is_over)
    }
}

/// A name as one folding compares it: its folder and its folded name.
type FoldedName = (Option<PathBuf>, Option<String>);

fn folded(path: &Path, folding: NameFolding) -> FoldedName {
    let name = path.file_name().map(|name| folding.key(&name.to_string_lossy()));
    (path.parent().map(Path::to_path_buf), name)
}

/// The held paths' names, and their parts' names, under one folding,
/// each with how many paths have it.
#[derive(Default)]
struct Folded {
    names: HashMap<FoldedName, usize>,
    parts: HashMap<FoldedName, usize>,
}

impl Folded {
    fn of(targets: &[TargetPath], folding: NameFolding) -> Self {
        let mut folded = Self::default();
        for target in targets {
            folded.insert(target, folding);
        }
        folded
    }

    fn insert(&mut self, target: &TargetPath, folding: NameFolding) {
        *self.names.entry(folded(target.as_path(), folding)).or_default() += 1;
        *self
            .parts
            .entry(folded(&target.part_path(), folding))
            .or_default() += 1;
    }

    fn remove(&mut self, target: &TargetPath, folding: NameFolding) {
        forget(&mut self.names, folded(target.as_path(), folding));
        forget(&mut self.parts, folded(&target.part_path(), folding));
    }
}

fn forget(names: &mut HashMap<FoldedName, usize>, name: FoldedName) {
    if let Some(count) = names.get_mut(&name) {
        *count -= 1;
        if *count == 0 {
            names.remove(&name);
        }
    }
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
