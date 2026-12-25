use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub enum StartError {
    Missing { program: PathBuf, error: io::Error },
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
        let (Self::Missing { program, error } | Self::Refused { program, error }) = self;
        write!(formatter, "{}: {error}", program.display())
    }
}

impl std::error::Error for StartError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        let (Self::Missing { error, .. } | Self::Refused { error, .. }) = self;
        Some(error)
    }
}
