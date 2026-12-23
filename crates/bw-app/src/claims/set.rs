//! The paths jobs hold, and when two of them would share one on disk.

use bw_core::path::{NameFolding, TargetPath};

/// The targets jobs hold. A target holds its part file's name too, so no
/// job's file lands on another's part, nor its part on another's file.
#[derive(Default)]
pub(crate) struct Claims {
    targets: Vec<TargetPath>,
}

impl Claims {
    pub(super) fn insert(&mut self, target: TargetPath) {
        self.targets.push(target);
    }

    /// Gives up one claim on `target`, as a job does once its plan names
    /// its file anew.
    pub(crate) fn release(&mut self, target: &TargetPath) {
        if let Some(index) = self.targets.iter().position(|held| held == target) {
            self.targets.swap_remove(index);
        }
    }

    /// Whether `target`, or its part, is a name a held target or its part
    /// has, as `folding` compares names.
    pub(super) fn holds(&self, target: &TargetPath, folding: NameFolding) -> bool {
        let part = target.part_path();
        self.targets.iter().any(|held| {
            let is_its_part = folding.is_same(&held.part_path(), target.as_path());
            folding.is_same(held.as_path(), target.as_path())
                || is_its_part
                || folding.is_same(held.as_path(), &part)
        })
    }
}
