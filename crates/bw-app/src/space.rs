use std::path::{Path, PathBuf};

use bw_core::ids::QueueId;
use bw_core::ports::{FreeSpace, StorageError, StorageErrorKind, StoragePort};

use bw_core::api::ErrorField;

use crate::engine::{absolute, unicode};
use crate::{AppError, Engine};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Room {
    Free(FreeSpace),
    /// The folder is on another machine, so nothing opened it to measure it.
    NetworkPath,
}

impl Engine {
    /// A folder that does not exist yet is measured by the nearest one above
    /// it, the volume the download will land on.
    pub async fn free_space(
        &self,
        directory: Option<PathBuf>,
        queue: Option<QueueId>,
    ) -> Result<Room, AppError> {
        let queue = self.queue(queue.unwrap_or(self.default_queue())).await?;
        let shared = &self.core.shared;
        let given = directory.or(queue.directory);
        let field = match given {
            Some(_) => ErrorField::Directory,
            None => ErrorField::StorageDefaultDir,
        };
        let folder = given.unwrap_or_else(|| shared.settings.get().default_dir.clone());
        if self.check_local(unicode(&folder, field)?).is_err() {
            return Ok(Room::NetworkPath);
        }
        absolute(&folder)?;
        let space = nearest(shared.storage.as_ref(), &folder).await;
        space.map(Room::Free).map_err(AppError::Storage)
    }
}

pub(crate) async fn nearest(storage: &dyn StoragePort, folder: &Path) -> Result<FreeSpace, StorageError> {
    let mut missing = None;
    for candidate in folder.ancestors() {
        match storage.free_space(candidate).await {
            Err(error) if error.kind == StorageErrorKind::NotFound => {
                missing.get_or_insert(error);
            }
            found => return found,
        }
    }
    Err(missing.expect("a path's ancestors start with itself"))
}
