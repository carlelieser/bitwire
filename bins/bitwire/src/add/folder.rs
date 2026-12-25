//! Worded from the refusal's kind and field alone, never with the path,
//! whose name is not valid text (#598).

use bw_core::api::{ErrorData, ErrorField, RefusalDetail, RpcError};

use crate::failure::Failure;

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
