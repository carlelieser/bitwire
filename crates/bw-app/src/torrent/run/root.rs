//! What is already at a torrent job's root folder when it lays its files
//! out (ARCHITECTURE §6.3).

use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;
use bw_core::torrent::Metainfo;

use crate::actor::Halt;
use crate::claims::placed_at;
use crate::halt::{file_exists, invalid_target, root_in_the_way, storage_halt};
use crate::transfer::Attempt;

impl Attempt<'_> {
    /// Applies the job's policy to what is already at its root folder: a
    /// link or a non-folder fails it under every policy, so nothing is
    /// written through or over it; a folder fails it under `Skip` and
    /// `Fail`, is numbered around under `Rename`, and is written into
    /// under `Overwrite`.
    pub(super) async fn check_root(&self, placed: &JobRecord) -> Result<(), Halt> {
        if !self.root_folder(placed).await? {
            return Ok(());
        }
        match placed.conflict.policy {
            policy @ (ConflictPolicy::Skip | ConflictPolicy::Fail) => Err(file_exists(policy)),
            ConflictPolicy::Rename | ConflictPolicy::Overwrite => Ok(()),
        }
    }

    /// Whether a folder is at the job's root; a link or a non-folder there
    /// fails it under every policy.
    pub(super) async fn root_folder(&self, placed: &JobRecord) -> Result<bool, Halt> {
        let storage = self.shared.storage.as_ref();
        let root = placed_at(&self.folder_of(placed), &placed.name).map_err(invalid_target)?;
        if !storage.exists(&root).await.map_err(storage_halt)? {
            return Ok(false);
        }
        match storage.is_folder(&root).await.map_err(storage_halt)? {
            true => Ok(true),
            false => Err(root_in_the_way()),
        }
    }
}

/// Whether the torrent's files lie below a folder named after it, rather
/// than being one file of that name.
pub(super) fn has_root_folder(torrent: &Metainfo) -> bool {
    (0..torrent.files().len()).any(|index| torrent.path(index).len() > 1)
}
