use bw_core::path::ConflictPolicy;
use bw_core::ports::JobRecord;
use bw_core::torrent::Metainfo;

use crate::actor::Halt;
use crate::claims::placed_at;
use crate::halt::{file_exists, invalid_target, root_in_the_way, storage_halt};
use crate::transfer::Attempt;

impl Attempt<'_> {
    /// A link or a non-folder fails the job under every policy, so nothing
    /// is written through or over it.
    pub(super) async fn check_root(&self, placed: &JobRecord) -> Result<(), Halt> {
        if !self.root_folder(placed).await? {
            return Ok(());
        }
        match placed.placement.conflict.policy {
            policy @ (ConflictPolicy::Skip | ConflictPolicy::Fail) => Err(file_exists(policy)),
            ConflictPolicy::Rename | ConflictPolicy::Overwrite => Ok(()),
        }
    }

    pub(super) async fn root_folder(&self, placed: &JobRecord) -> Result<bool, Halt> {
        let storage = self.shared.storage.as_ref();
        let root = placed_at(&self.folder_of(placed), &placed.source.name).map_err(invalid_target)?;
        if !storage.exists(&root).await.map_err(storage_halt)? {
            return Ok(false);
        }
        match storage.is_folder(&root).await.map_err(storage_halt)? {
            true => Ok(true),
            false => Err(root_in_the_way()),
        }
    }
}

pub(super) fn has_root_folder(torrent: &Metainfo) -> bool {
    (0..torrent.files().len()).any(|index| torrent.path(index).len() > 1)
}
