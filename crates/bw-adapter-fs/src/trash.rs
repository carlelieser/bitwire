//! Moving finished files to the Trash or Recycle Bin. The `trash` crate is
//! named only here, since it gets no more releases.

use std::path::{Path, PathBuf};

use bw_core::ports::{StorageError, StorageErrorKind};

use crate::io::storage_error;

/// Where trashed files go.
#[derive(Clone, Debug)]
pub enum Trash {
    System,
    /// A folder on the same volume, for tests and machines with no Trash.
    Folder(PathBuf),
}

impl Trash {
    pub fn take(&self, path: &Path) -> Result<(), StorageError> {
        let failed = |error: std::io::Error| storage_error("trash", path, &error);
        // A link is trashed itself, so a broken one still counts as there.
        path.symlink_metadata().map_err(failed)?;
        match self {
            Self::System => context().delete(path).map_err(|error| StorageError {
                kind: StorageErrorKind::Other,
                operation: "trash",
                path: Some(path.to_owned()),
                message: error.to_string(),
            }),
            Self::Folder(folder) => {
                let name = path.file_name().unwrap_or_default();
                std::fs::rename(path, folder.join(name)).map_err(failed)
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn context() -> trash::TrashContext {
    trash::TrashContext::new()
}

/// Asks the system rather than Finder, which would need the person's
/// permission to be controlled.
#[cfg(target_os = "macos")]
fn context() -> trash::TrashContext {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};

    let mut context = trash::TrashContext::new();
    context.set_delete_method(DeleteMethod::NsFileManager);
    context
}
