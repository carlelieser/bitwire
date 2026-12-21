//! Asking how much room a download's folder has.

use std::path::PathBuf;

use bw_core::ids::QueueId;
use bw_core::ports::FreeSpace;

use crate::engine::absolute;
use crate::{AppError, Engine};

impl Engine {
    /// The room on the volume of the folder `job.add` would pick for these
    /// options: `directory`, else the queue's folder, else `storage.default_dir`.
    pub async fn free_space(
        &self,
        directory: Option<PathBuf>,
        queue: Option<QueueId>,
    ) -> Result<FreeSpace, AppError> {
        if let Some(directory) = &directory {
            absolute(directory)?;
        }
        let queue = self.queue(queue.unwrap_or(self.default_queue())).await?;
        let shared = &self.core.shared;
        let folder = directory
            .or(queue.directory)
            .unwrap_or_else(|| shared.settings.get().default_dir.clone());
        shared
            .storage
            .free_space(&folder)
            .await
            .map_err(AppError::Storage)
    }
}
