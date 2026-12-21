//! macOS. Asks the system rather than Finder, which would need the
//! person's permission to be controlled.

use std::path::Path;

use bw_core::ports::{StorageError, StorageErrorKind, Trashed};
use trash::macos::{DeleteMethod, TrashContextExtMacos};

use super::failure;

pub fn take(path: &Path) -> Result<Trashed, StorageError> {
    let mut context = trash::TrashContext::new();
    context.set_delete_method(DeleteMethod::NsFileManager);
    context
        .delete(path)
        .map_err(|error| failure("trash", path, &error))?;
    Ok(Trashed::Final)
}

pub fn give_back(_trashed: &str, path: &Path) -> Result<(), StorageError> {
    Err(StorageError {
        kind: StorageErrorKind::Other,
        operation: "restore",
        path: Some(path.to_owned()),
        message: "this system's Trash gives files back only through the Finder".to_owned(),
    })
}
