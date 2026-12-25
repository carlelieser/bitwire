//! A path of Bitwire's own, and the three ways a line names one (A-123,
//! A-140): in full on stderr, for the person at their own terminal; with
//! the home folder written as `~` (`%USERPROFILE%` on Windows) in the log,
//! so no account name gets in (FEATURES F-7.3); and by its folder's role,
//! with no path at all, on a stderr that is no terminal, which whatever
//! reads it may keep as a log. A client that started the engine names the
//! folders it asked for in their place ([`in_full`]).
//!
//! An [`OwnPath`] is one of the engine's roots, which [`Roots`] holds,
//! or a root joined with a name fixed in the code. The roots come only
//! from a `Location`, which only `location::locate` makes from a
//! process's folder settings: whatever is passed as the data or config
//! folder is an own folder, by definition (A-150).
//!
//! No path is resolved here: a folder given through a link to the home
//! folder is not seen to be in it. The engine, which names its data
//! folder by the path it resolves to (ARCHITECTURE §9.1), also gives the
//! home folder's resolved path ([`Home::resolved_by`]).

use std::fmt;
use std::path::{Path, PathBuf};

use crate::location::Location;
use crate::paths::{self, Endpoint};

mod home;
mod named;
mod style;
#[cfg(test)]
mod tests;

pub use self::home::Home;
pub use self::named::{CONFIG_FOLDER, DATA_FOLDER, in_full};
pub use self::style::{Style, in_home};

/// The engine's own roots, made once from where the engine lives.
#[derive(Clone, PartialEq, Eq)]
pub struct Roots {
    data: PathBuf,
    config: PathBuf,
    endpoint: PathBuf,
    /// The file the engine writes its endpoint to, which the log names in
    /// the endpoint's place.
    record: PathBuf,
    home: Home,
}

impl Roots {
    /// The roots of the engine at `location`, which only
    /// `location::locate` makes, for the person whose home is `home`. The
    /// only way to make roots, so the only way to make an [`OwnPath`].
    pub fn new(location: &Location, home: Home) -> Self {
        let endpoint = match location.endpoint() {
            Endpoint::Socket(path) => path.clone(),
            Endpoint::Pipe(name) => PathBuf::from(name),
        };
        Self {
            data: location.data().to_path_buf(),
            config: location.config().to_path_buf(),
            endpoint,
            record: paths::endpoint_record(location.data()),
            home,
        }
    }

    /// The data folder.
    pub fn data(&self) -> OwnPath {
        self.own(&self.data, Root::Data)
    }

    /// The folder `config.toml` is read from: the data folder's role when
    /// it is the data folder.
    pub fn config(&self) -> OwnPath {
        let root = if self.config == self.data {
            Root::Data
        } else {
            Root::Config
        };
        self.own(&self.config, root)
    }

    /// Where the engine listens: its socket, or its pipe's name, in full.
    /// The log names the record that holds it instead, as a pipe's or a
    /// runtime socket's name is a hash of the data folder's path, so of
    /// the account name (A-141). Nothing is joined on it
    /// ([`OwnPath::join`]).
    pub fn endpoint(&self) -> OwnPath {
        OwnPath {
            logged_as: Some(self.record.clone()),
            ..self.own(&self.endpoint, Root::Endpoint)
        }
    }

    fn own(&self, path: &Path, root: Root) -> OwnPath {
        OwnPath {
            path: path.to_path_buf(),
            logged_as: None,
            home: self.home.clone(),
            root,
            names: Vec::new(),
        }
    }
}

/// Which root an own path is in, which names it on a line with no path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    Data,
    Config,
    Endpoint,
}

/// Roots hold the person's folders: written as the log writes them.
impl fmt::Debug for Roots {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Roots")
            .field("data", &self.data())
            .field("config", &self.config())
            .field("endpoint", &self.endpoint())
            .finish()
    }
}

/// One of the engine's roots, or a root joined with a name fixed in the code.
#[derive(Clone, PartialEq, Eq)]
pub struct OwnPath {
    path: PathBuf,
    /// For the endpoint, the record the log names in its place.
    logged_as: Option<PathBuf>,
    home: Home,
    root: Root,
    /// The names joined on the root, in order.
    names: Vec<&'static str>,
}

impl OwnPath {
    /// This path joined with `name`, such as `paths::DATABASE`. The name
    /// is fixed in the code, so no path of a job's can be joined on.
    ///
    /// # Panics
    ///
    /// On the endpoint, a socket or a pipe and not a folder: the log names
    /// it by its record, and a path under it would carry its hashed name.
    #[must_use]
    pub fn join(&self, name: &'static str) -> Self {
        assert!(
            self.logged_as.is_none(),
            "nothing is joined on the endpoint: it is not a folder"
        );
        let mut names = self.names.clone();
        names.push(name);
        Self {
            path: self.path.join(name),
            logged_as: None,
            home: self.home.clone(),
            root: self.root,
            names,
        }
    }

    /// The whole path, to open the file or to show at the terminal.
    pub fn full(&self) -> &Path {
        &self.path
    }

    /// The path as `form` writes it.
    pub fn shown(&self, form: Form) -> Shown<'_> {
        Shown { path: self, form }
    }

    fn logged(&self) -> String {
        match &self.logged_as {
            Some(record) => format!("the endpoint {} records", self.home_marked(record)),
            None => self.home_marked(&self.path),
        }
    }

    /// By its root's role and the names joined on it: no path at all.
    fn unnamed(&self) -> String {
        let root = match self.root {
            Root::Data => DATA_FOLDER,
            Root::Config => CONFIG_FOLDER,
            Root::Endpoint => {
                return format!("the endpoint {} in {DATA_FOLDER} records", paths::ENDPOINT_RECORD);
            }
        };
        if self.names.is_empty() {
            root.to_owned()
        } else {
            format!("{} in {root}", self.names.join("/"))
        }
    }

    /// `path` with the home folder as its mark.
    fn home_marked(&self, path: &Path) -> String {
        let path = path.to_string_lossy();
        self.home
            .paths()
            .find_map(|home| in_home(&path, &home.to_string_lossy(), Style::HOST))
            .unwrap_or_else(|| path.into_owned())
    }
}

/// The log's form: the home folder as `~`.
impl fmt::Display for OwnPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.logged())
    }
}

/// As the log writes it, so a `{:?}` names no account either.
impl fmt::Debug for OwnPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "OwnPath({self})")
    }
}

/// Where a line goes, which decides how it writes an own path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The log: the home folder as `~`.
    Logged,
    /// stderr, for the person at their own terminal: in full.
    Full,
    /// stderr that is no terminal, which whatever reads it may keep as a
    /// log: by role, `engine.db in the data folder`, with no path at all.
    Unnamed,
}

/// An own path as one form writes it.
pub struct Shown<'a> {
    path: &'a OwnPath,
    form: Form,
}

impl fmt::Display for Shown<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.form {
            Form::Logged => write!(formatter, "{}", self.path),
            Form::Full => write!(formatter, "{}", self.path.full().display()),
            Form::Unnamed => formatter.write_str(&self.path.unnamed()),
        }
    }
}

/// A line that names own paths. Its `Display` is the log's copy;
/// [`OwnLine::on_stderr`] is stderr's.
pub trait OwnLine {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result;

    /// The line for the person at their own terminal: each own path in full.
    fn terminal(&self) -> OnStderr<'_, Self> {
        OnStderr(self, Form::Full)
    }

    /// The line for stderr: each own path in full when it is a terminal,
    /// else by its role, with no path ([`Form::Unnamed`]).
    fn on_stderr(&self, is_terminal: bool) -> OnStderr<'_, Self> {
        OnStderr(self, if is_terminal { Form::Full } else { Form::Unnamed })
    }
}

/// A line written for stderr.
pub struct OnStderr<'a, T: ?Sized>(&'a T, Form);

impl<T: OwnLine + ?Sized> fmt::Display for OnStderr<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_line(formatter, self.1)
    }
}
