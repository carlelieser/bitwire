//! The data folder, owner-only before anything else is touched
//! (ARCHITECTURE §9.1): made so, repaired, or refused, in the Product
//! owner's words (P-83). A refusal names the full path, as it is shown to
//! the person; the line a repair leaves for the log names none.

use std::io;
use std::path::Path;

use bw_private::{Folder, Refusal};

use crate::StartError;

/// The one line a repair leaves, for the process that runs the engine to
/// log.
pub(crate) const REPAIRED: &str = "made its data folder private to this account";

/// Why the data folder was refused.
#[derive(Debug)]
pub enum FolderRefusal {
    /// It belongs to another user of this computer.
    ForeignOwner,
    /// It could not be read or made owner-only.
    NotPrivate(io::Error),
    /// Its volume keeps no modes or access lists, so it reads back open.
    NotKept,
}

pub(crate) fn ensure(data_dir: &Path) -> Result<Folder, StartError> {
    let refused = |refusal| StartError::DataFolder {
        path: data_dir.to_owned(),
        refusal,
    };
    bw_private::ensure_dir_private(data_dir).map_err(|refusal| match refusal {
        Refusal::NotMade(source) => StartError::Io {
            action: "create",
            path: data_dir.to_owned(),
            source,
        },
        Refusal::ForeignOwner => refused(FolderRefusal::ForeignOwner),
        Refusal::NotPrivate(source) => refused(FolderRefusal::NotPrivate(source)),
        Refusal::NotKept => refused(FolderRefusal::NotKept),
    })
}

pub(crate) fn refusal_text(path: &Path, refusal: &FolderRefusal) -> String {
    let path = path.display();
    match refusal {
        FolderRefusal::ForeignOwner => {
            format!(
                "Bitwire can't use its data folder, {path}, because it belongs to another user of this computer."
            )
        }
        FolderRefusal::NotPrivate(reason) => format!(
            "Bitwire didn't start because it couldn't make its data folder, {path}, private to your account: {reason}."
        ),
        FolderRefusal::NotKept => format!(
            "Bitwire didn't start because its data folder, {path}, is on a drive that can't keep it private to your account. Choose a folder on another drive."
        ),
    }
}
