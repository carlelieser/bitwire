//! What a client trusts before it sends the engine anything (A-167): the
//! data folder, which must pass the engine's own walk before a file in it
//! is read; each file the engine left there, read only when it is the
//! user's own private regular file, never through a link; and the program
//! answering at the endpoint, which must run as this user before the token
//! is sent to it.

use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use bw_core::exit::Refusal;
use bw_core::paths::Endpoint;
use bw_private::{FileRefusal, Refusal as Walked};

/// Why a client did not trust what it found. It travels as the
/// [`io::Error`] of the call that met it, `PermissionDenied`, and is read
/// back with [`Distrust::of`].
#[derive(Debug)]
pub enum Distrust {
    /// The data folder, or a file in it, does not pass: the refusal the
    /// engine's start gives such a folder, and its reason.
    Folder { refusal: Refusal, reason: String },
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
                Refusal::DataFolderUnkept => "data_folder_unkept",
                Refusal::OthersCanChange => "others_can_change",
                _ => "data_folder_not_private",
            },
        }
    }
}

impl fmt::Display for Distrust {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Folder { reason, .. } => write!(formatter, "the data folder is refused ({}): {reason}", self.kind()),
            Self::EngineNotYours { .. } => formatter.write_str("the engine's program belongs to another user"),
        }
    }
}

impl std::error::Error for Distrust {}

impl From<Distrust> for io::Error {
    fn from(distrust: Distrust) -> Self {
        io::Error::new(io::ErrorKind::PermissionDenied, distrust)
    }
}

/// The data folder at `data_dir`, by the engine's walk: its resolved path,
/// or none when it is not there.
pub(crate) fn folder(data_dir: &Path) -> io::Result<Option<PathBuf>> {
    bw_private::check_dir_private(data_dir).map_err(|walked| io::Error::from(walk_distrust(walked)))
}

fn walk_distrust(walked: Walked) -> Distrust {
    let (refusal, reason) = match walked {
        Walked::NotMade(error) | Walked::NotPrivate(error) => (Refusal::DataFolderNotPrivate, error.to_string()),
        Walked::ForeignOwner => (
            Refusal::DataFolderForeign,
            "it belongs to another user of this computer".to_owned(),
        ),
        Walked::NotKept => (
            Refusal::DataFolderUnkept,
            "its drive can't keep it private to this account".to_owned(),
        ),
        Walked::OthersCanChange => (
            Refusal::OthersCanChange,
            "other people on this computer can change it".to_owned(),
        ),
    };
    Distrust::Folder { refusal, reason }
}

/// The text of the file `name` the engine left in the data folder,
/// once the folder passes; `NotFound` when either is not there.
pub(crate) fn read(data_dir: &Path, name: &str) -> io::Result<String> {
    let Some(folder) = folder(data_dir)? else {
        return Err(io::ErrorKind::NotFound.into());
    };
    let mut file = bw_private::open_private_file(&folder.join(name)).map_err(|refused| match refused {
        FileRefusal::Unread(error) => error,
        refused => io::Error::from(Distrust::Folder {
            refusal: Refusal::DataFolderNotPrivate,
            reason: format!("its {name} is refused: {refused}"),
        }),
    })?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(text)
}
