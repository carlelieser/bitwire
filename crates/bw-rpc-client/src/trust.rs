//! Checks run before the token is sent: the data folder passes the engine's
//! walk, files are the user's own private regular files, and the endpoint's
//! program runs as this user.

use std::fmt;
use std::io;
use std::path::Path;

use bw_core::exit::{Refusal, Refused};
use bw_core::paths::Endpoint;
use bw_private::{CheckedFolder, FileRefusal, Refusal as Walked};

/// Travels as a `PermissionDenied` [`io::Error`]; read back with [`Distrust::of`].
#[derive(Debug)]
pub enum Distrust {
    Folder {
        refusal: Refusal,
        reason: String,
        depth: Option<usize>,
        /// None when the folder itself was refused.
        file: Option<String>,
    },
    EngineNotYours {
        endpoint: Endpoint,
    },
}

impl Distrust {
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref()?.downcast_ref()
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::EngineNotYours { .. } => "engine_not_yours",
            Self::Folder { refusal, .. } => match refusal {
                Refusal::DataFolderForeign => "data_folder_foreign",
                Refusal::ForeignLinkAbove => "foreign_link_above",
                Refusal::DataFolderUnkept => "data_folder_unkept",
                Refusal::OthersCanChange => "others_can_change",
                _ => "data_folder_not_private",
            },
        }
    }

    pub fn marked(&self) -> Option<Refused> {
        let Self::Folder {
            refusal,
            reason,
            depth,
            ..
        } = self
        else {
            return None;
        };
        Some(Refused {
            depth: *depth,
            ..Refused::new(Some(*refusal), reason.as_str())
        })
    }
}

impl fmt::Display for Distrust {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder { reason, .. } => write!(
                formatter,
                "the data folder is refused ({}): {reason}",
                self.kind()
            ),
            Self::EngineNotYours { .. } => {
                formatter.write_str("the engine's program belongs to another user")
            }
        }
    }
}

impl std::error::Error for Distrust {}

impl From<Distrust> for io::Error {
    fn from(distrust: Distrust) -> Self {
        io::Error::new(io::ErrorKind::PermissionDenied, distrust)
    }
}

/// Held after the engine's walk (#489); `NotFound` is left for the engine to make.
fn folder(data_dir: &Path) -> io::Result<CheckedFolder> {
    match CheckedFolder::open(data_dir) {
        Ok(folder) => Ok(folder),
        Err(Walked::NotPrivate(error)) if error.kind() == io::ErrorKind::NotFound => Err(error),
        Err(walked) => Err(walk_distrust(walked).into()),
    }
}

fn walk_distrust(walked: Walked) -> Distrust {
    let (refusal, reason, depth) = match walked {
        Walked::NotMade(error) | Walked::NotPrivate(error) => {
            (Refusal::DataFolderNotPrivate, error.to_string(), None)
        }
        Walked::ForeignOwner => (Refusal::DataFolderForeign, FOREIGN.to_owned(), None),
        Walked::ForeignLinkAbove { depth, .. } => (
            Refusal::ForeignLinkAbove,
            "a link on the way to it is another user's".to_owned(),
            Some(depth),
        ),
        Walked::NotKept => (
            Refusal::DataFolderUnkept,
            "its drive can't keep it private to this account".to_owned(),
            None,
        ),
        Walked::OthersCanChange => (
            Refusal::OthersCanChange,
            "other people on this computer can change it".to_owned(),
            None,
        ),
    };
    Distrust::Folder {
        refusal,
        reason,
        depth,
        file: None,
    }
}

const FOREIGN: &str = "it belongs to another user of this computer";

pub(crate) fn read(data_dir: &Path, name: &str) -> io::Result<String> {
    let bytes = bw_private::read_private(&folder(data_dir)?, name).map_err(|refused| match refused {
        FileRefusal::Unread(error) => error,
        refused => io::Error::from(Distrust::Folder {
            refusal: Refusal::DataFolderNotPrivate,
            reason: format!("its {name} is refused: {refused}"),
            depth: None,
            file: Some(name.to_owned()),
        }),
    })?;
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
