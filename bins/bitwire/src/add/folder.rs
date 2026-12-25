//! A folder whose name is not valid text, worded from the refusal's kind
//! and field alone, never with its path (#598, P-146).

use bw_core::api::{ErrorData, ErrorField, RefusalDetail, RpcError};

use crate::failure::Failure;

/// `--dir` named a folder whose name, or a name above it, is not valid text.
pub fn given() -> Failure {
    Failure::refused(
        "the folder given to --dir has characters in its name, or in a folder above it, that bitwire can't read",
    )
    .hint("give another folder, or rename it.")
}

/// No folder was given, and the system's download folder is not valid text.
fn system() -> Failure {
    Failure::refused("your system's download folder has characters in its name that bitwire can't read")
        .hint("give a folder with --dir, or set one with 'bitwire config set storage.default_dir <folder>'.")
}

/// The words for the engine's `folder_not_unicode`, if `refusal` is one.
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
