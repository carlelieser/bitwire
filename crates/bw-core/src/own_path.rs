//! A path of Bitwire's own as its logs write it (FEATURES F-7.3): one of
//! the engine's folders or a file in one, with the home folder written as
//! `~` (`%USERPROFILE%` on Windows), so no account name appears. A log line
//! names a path only through this type, and it is made only from the
//! engine's own folders, so a job's path cannot get into one.

use std::fmt;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use crate::location::Location;
use crate::paths::Endpoint;

/// How logs write the home folder.
const HOME: &str = if cfg!(windows) { "%USERPROFILE%" } else { "~" };

/// The person's home folder, which logs never spell out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Home(Option<PathBuf>);

impl Home {
    /// `path`, as the platform gives it (`dirs::home_dir`); one that is
    /// not absolute is none, as no folder of Bitwire's is under it.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self(path.filter(|path| path.is_absolute()))
    }
}

/// One of the engine's folders, or a path derived from one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnPath {
    path: PathBuf,
    home: Home,
}

impl OwnPath {
    /// The data folder.
    pub fn data(location: &Location, home: &Home) -> Self {
        Self::of(location.data.clone(), home)
    }

    /// The folder `config.toml` is read from.
    pub fn config(location: &Location, home: &Home) -> Self {
        Self::of(location.config.clone(), home)
    }

    /// Where the engine listens: its socket, or its pipe's name.
    pub fn endpoint(location: &Location, home: &Home) -> Self {
        let path = match &location.endpoint {
            Endpoint::Socket(path) => path.clone(),
            Endpoint::Pipe(name) => PathBuf::from(name),
        };
        Self::of(path, home)
    }

    /// The path `derive` makes of this one, such as `paths::database`; a
    /// function, not a closure, so it carries no other path in.
    #[must_use]
    pub fn derived(&self, derive: fn(&Path) -> PathBuf) -> Self {
        Self::of(derive(&self.path), &self.home)
    }

    /// The whole path, for output a person asks for at the terminal.
    pub fn full(&self) -> &Path {
        &self.path
    }

    fn of(path: PathBuf, home: &Home) -> Self {
        Self {
            path,
            home: home.clone(),
        }
    }
}

/// The log form: the home folder as `~`, matched by whole components.
impl fmt::Display for OwnPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let home = self.home.0.as_deref();
        let Some(rest) = home.and_then(|home| self.path.strip_prefix(home).ok()) else {
            return write!(formatter, "{}", self.path.display());
        };
        formatter.write_str(HOME)?;
        if rest.as_os_str().is_empty() {
            return Ok(());
        }
        write!(formatter, "{MAIN_SEPARATOR}{}", rest.display())
    }
}

#[cfg(test)]
mod tests;
