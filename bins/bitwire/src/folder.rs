//! The folder given to `--dir`, read as the engine takes it, and refusals
//! worded from their kind and field alone, never with the path, whose name
//! is not valid text (#598).

use std::path::Path;

use bw_core::api::{ErrorData, ErrorField, RefusalDetail, RpcError};

use crate::failure::Failure;

/// The engine takes an absolute folder.
pub fn directory(path: &Path) -> Result<String, Failure> {
    let absolute = std::path::absolute(path).map_err(|error| {
        Failure::refused(format!(
            "Bitwire can't read the folder {}: {error}",
            path.display()
        ))
    })?;
    absolute.to_str().map(str::to_owned).ok_or_else(given)
}

pub fn given() -> Failure {
    Failure::refused(
        "the folder given to --dir has characters in its name, or in a folder above it, that bitwire can't read",
    )
    .hint("give another folder, or rename it.")
}

fn system() -> Failure {
    Failure::refused("your system's download folder has characters in its name that bitwire can't read")
        .hint("give a folder with --dir, or set one with 'bitwire config set storage.default_dir <folder>'.")
}

pub fn of_refusal(refusal: &RpcError) -> Option<Failure> {
    let data: ErrorData = serde_json::from_value(refusal.data.clone()).ok()?;
    if data.detail != Some(RefusalDetail::FolderNotUnicode) {
        return None;
    }
    Some(match data.field {
        Some(ErrorField::StorageDefaultDir) => system(),
        _ => given(),
    })
}
