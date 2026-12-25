use std::path::Path;

use bw_core::ids::JobId;
use bw_core::ports::{FileState, RemovalFile, StateWrite};

use crate::owed_work::{Outcome, Pass};
use crate::remove_torrent::journal::{Entry, remove_folders, state_of, work_on};
use crate::remove_torrent::record;

impl Pass<'_> {
    pub(crate) async fn torrent(&mut self, job: JobId, folder: &Path, files: &[RemovalFile]) -> Outcome {
        if self.listed.ids.contains(&job) {
            return Outcome::Skipped;
        }
        let mut is_left = false;
        for (ordinal, file) in (0_u32..).zip(files) {
            if file.state != FileState::Pending {
                continue;
            }
            let is_recorded = match self.file(folder, file).await {
                Ok(state) => record(self.jobs, StateWrite::SetRemovalFile { job, ordinal, state }).await,
                Err(()) => false,
            };
            is_left |= !is_recorded;
        }
        if is_left {
            return Outcome::Left;
        }
        // A folder that still holds something stays, as the removal leaves it.
        let paths = files.iter().map(|file| file.path.as_path());
        let _kept = remove_folders(self.storage, folder, paths).await;
        Outcome::Done
    }

    /// Whether a listed job has `path` or a folder it is in beneath
    /// `folder`, as a torrent added again has its root.
    async fn is_held(&mut self, folder: &Path, path: &Path) -> bool {
        for each in path.ancestors().take_while(|each| *each != folder) {
            if self.listed.has_path(self.storage, each).await {
                return true;
            }
        }
        false
    }

    /// What became of `file`: one whose path no torrent's file beneath
    /// `folder` can have, or that a listed job has now, stays untouched and
    /// counts as gone; the disk's refusal leaves it pending.
    async fn file(&mut self, folder: &Path, file: &RemovalFile) -> Result<FileState, ()> {
        let Some(entry) = Entry::of_row(folder, file) else {
            return Ok(FileState::Deleted);
        };
        if self.is_held(folder, entry.target.as_path()).await {
            return Ok(FileState::Deleted);
        }
        let went = work_on(self.storage, &entry).await.map_err(drop)?;
        Ok(state_of(went.as_ref()))
    }
}
