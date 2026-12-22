//! Why a client could not start the engine, each cause apart, so the
//! client can say what to do about it.

use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum StartError {
    /// No program at that path, or of that name on the `PATH`.
    Missing { program: PathBuf, error: io::Error },
    /// The data folder, which the engine works in, could not be created.
    DataFolder { folder: PathBuf, error: io::Error },
    /// The system refused to start the program for another reason, such
    /// as one that may not be run.
    Refused { program: PathBuf, error: io::Error },
}

impl StartError {
    pub(super) fn spawning(program: PathBuf, error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::NotFound {
            Self::Missing { program, error }
        } else {
            Self::Refused { program, error }
        }
    }
}

impl fmt::Display for StartError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (path, error) = match self {
            Self::Missing { program, error } | Self::Refused { program, error } => (program, error),
            Self::DataFolder { folder, error } => (folder, error),
        };
        write!(formatter, "{}: {error}", path.display())
    }
}

impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Missing { error, .. } | Self::DataFolder { error, .. } | Self::Refused { error, .. } => {
                Some(error)
            }
        }
    }
}
