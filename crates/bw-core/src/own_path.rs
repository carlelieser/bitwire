//! The log writes home as `~`, so no account name gets in, and a non-terminal
//! stderr names paths by role. No path is resolved here.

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

#[derive(Clone, PartialEq, Eq)]
pub struct Roots {
    data: PathBuf,
    config: PathBuf,
    endpoint: PathBuf,
    record: PathBuf,
    home: Home,
}

impl Roots {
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

    pub fn data(&self) -> OwnPath {
        self.own(&self.data, Root::Data)
    }

    pub fn config(&self) -> OwnPath {
        let root = if self.config == self.data {
            Root::Data
        } else {
            Root::Config
        };
        self.own(&self.config, root)
    }

    /// The log names the record that holds it instead, as a pipe's or runtime
    /// socket's name is a hash of the data folder's path, and so of the account
    /// name.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    Data,
    Config,
    Endpoint,
}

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

#[derive(Clone, PartialEq, Eq)]
pub struct OwnPath {
    path: PathBuf,
    logged_as: Option<PathBuf>,
    home: Home,
    root: Root,
    names: Vec<&'static str>,
}

impl OwnPath {
    /// # Panics
    ///
    /// On the endpoint, whose path would carry its hashed name.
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

    pub fn full(&self) -> &Path {
        &self.path
    }

    pub fn shown(&self, form: Form) -> Shown<'_> {
        Shown { path: self, form }
    }

    fn logged(&self) -> String {
        match &self.logged_as {
            Some(record) => format!("the endpoint {} records", self.home_marked(record)),
            None => self.home_marked(&self.path),
        }
    }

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

    fn home_marked(&self, path: &Path) -> String {
        let path = path.to_string_lossy();
        self.home
            .paths()
            .find_map(|home| in_home(&path, &home.to_string_lossy(), Style::HOST))
            .unwrap_or_else(|| path.into_owned())
    }
}

impl fmt::Display for OwnPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.logged())
    }
}

impl fmt::Debug for OwnPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "OwnPath({self})")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Logged,
    Full,
    Unnamed,
}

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

pub trait OwnLine {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result;

    fn terminal(&self) -> OnStderr<'_, Self> {
        OnStderr(self, Form::Full)
    }

    fn on_stderr(&self, is_terminal: bool) -> OnStderr<'_, Self> {
        OnStderr(self, if is_terminal { Form::Full } else { Form::Unnamed })
    }
}

pub struct OnStderr<'a, T: ?Sized>(&'a T, Form);

impl<T: OwnLine + ?Sized> fmt::Display for OnStderr<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_line(formatter, self.1)
    }
}
