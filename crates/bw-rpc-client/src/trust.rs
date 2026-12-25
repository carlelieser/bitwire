//! What a client trusts before it sends the engine anything (A-167): the
//! data folder, which must pass the engine's own walk before a file in it
//! is read; each file the engine left there, read only when it is the
//! user's own private regular file, never through a link; and the program
//! answering at the endpoint, which must run as this user before the token
//! is sent to it.

use std::fmt;
use std::io;
use std::path::Path;

use bw_core::exit::{Refusal, Refused};
use bw_core::paths::Endpoint;
use bw_private::{CheckedFolder, FileRefusal, Refusal as Walked};

/// Why a client did not trust what it found. It travels as the
/// [`io::Error`] of the call that met it, `PermissionDenied`, and is read
/// back with [`Distrust::of`].
#[derive(Debug)]
pub enum Distrust {
    /// The data folder, or a file in it, does not pass: the refusal the
    /// engine's start gives such a folder, its reason, and for a link of
    /// another user's above it, how far above it is, as the engine marks
    /// it (P-134).
    Folder {
        refusal: Refusal,
        reason: String,
        depth: Option<usize>,
        /// The file the engine left that was refused, by name; none when
        /// the folder itself was.
        file: Option<String>,
    },
    /// The program answering at `endpoint` runs as another user: nothing
    /// was sent to it.
    EngineNotYours { endpoint: Endpoint },
}

impl Distrust {
    /// The distrust `error` carries; none for any other error.
    pub fn of(error: &io::Error) -> Option<&Self> {
        error.get_ref()?.downcast_ref()
    }

    /// Its typed kind, as the engine's marks are written.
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

    /// A refused folder as the engine would mark it, for the sentence
    /// `bw_core::exit` words it in; none for any other distrust.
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

/// The data folder at `data_dir`, checked by the engine's walk and held
/// (#489); `NotFound` when it is not there, for the engine to make.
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

/// The text of the file `name` the engine left in the data folder,
/// once the folder passes; `NotFound` when either is not there.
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
