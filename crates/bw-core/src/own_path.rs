//! A path of Bitwire's own, and the two ways a line names one (A-123):
//! in full on stderr, for the person at their own terminal, and with the
//! home folder written as `~` (`%USERPROFILE%` on Windows) in the log, so
//! no account name gets in (FEATURES F-7.3).
//!
//! An [`OwnPath`] is one of the engine's roots, which [`Roots`] holds,
//! or a root joined with a name fixed in the code. Nothing else makes
//! one, so a job's path or the download folder never becomes one.
//!
//! No path is resolved: a folder given through a link to the home folder
//! is not seen to be in it.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::location::Location;
use crate::paths::Endpoint;

#[cfg(test)]
mod tests;

/// The person's home folder, which the log never spells out.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Home(Option<PathBuf>);

impl Home {
    /// `path`, as the platform gives it (`dirs::home_dir`). One that is not
    /// absolute, or is a root such as `/`, is none: no folder of Bitwire's
    /// is told apart by being under it.
    pub fn new(path: Option<PathBuf>) -> Self {
        let is_folder = |path: &PathBuf| {
            path.is_absolute()
                && path
                    .components()
                    .any(|part| matches!(part, std::path::Component::Normal(_)))
        };
        Self(path.filter(is_folder))
    }
}

/// Never the folder: it names the account.
impl fmt::Debug for Home {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Home(..)")
    }
}

/// The engine's own roots, made once from where the engine lives.
#[derive(Clone, PartialEq, Eq)]
pub struct Roots {
    data: PathBuf,
    config: PathBuf,
    endpoint: PathBuf,
    home: Home,
}

impl Roots {
    /// The roots of the engine at `location`, as `location::locate` or the
    /// engine's own config gives it, for the person whose home is `home`.
    pub fn new(location: &Location, home: Home) -> Self {
        let endpoint = match &location.endpoint {
            Endpoint::Socket(path) => path.clone(),
            Endpoint::Pipe(name) => PathBuf::from(name),
        };
        Self {
            data: location.data.clone(),
            config: location.config.clone(),
            endpoint,
            home,
        }
    }

    /// The data folder.
    pub fn data(&self) -> OwnPath {
        self.own(&self.data)
    }

    /// The folder `config.toml` is read from.
    pub fn config(&self) -> OwnPath {
        self.own(&self.config)
    }

    /// Where the engine listens: its socket, or its pipe's name.
    pub fn endpoint(&self) -> OwnPath {
        self.own(&self.endpoint)
    }

    fn own(&self, path: &Path) -> OwnPath {
        OwnPath {
            path: path.to_path_buf(),
            home: self.home.clone(),
        }
    }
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
    home: Home,
}

impl OwnPath {
    /// This path joined with `name`, such as `paths::DATABASE`. The name
    /// is fixed in the code, so no path of a job's can be joined on.
    #[must_use]
    pub fn join(&self, name: &'static str) -> Self {
        Self {
            path: self.path.join(name),
            home: self.home.clone(),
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
        let path = self.path.to_string_lossy();
        let home = self.home.0.as_deref().map(Path::to_string_lossy);
        home.and_then(|home| in_home(&path, &home, Style::HOST))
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
        }
    }
}

/// A line that names own paths. Its `Display` is the log's copy;
/// [`OwnLine::terminal`] is stderr's.
pub trait OwnLine {
    fn write_line(&self, formatter: &mut fmt::Formatter<'_>, form: Form) -> fmt::Result;

    /// The line for stderr: each own path in full.
    fn terminal(&self) -> Terminal<'_, Self> {
        Terminal(self)
    }
}

/// A line written for stderr.
pub struct Terminal<'a, T: ?Sized>(&'a T);

impl<T: OwnLine + ?Sized> fmt::Display for Terminal<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.write_line(formatter, Form::Full)
    }
}

/// How a platform writes and compares paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// `\` or `/` between names, any case alike, `%USERPROFILE%` for home.
    Windows,
    /// `/` between names, any case alike, as its default volumes are.
    MacOs,
    /// `/` between names, each case its own.
    Linux,
}

impl Style {
    /// This platform's.
    pub const HOST: Self = if cfg!(windows) {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::MacOs
    } else {
        Self::Linux
    };

    fn mark(self) -> &'static str {
        match self {
            Self::Windows => "%USERPROFILE%",
            Self::MacOs | Self::Linux => "~",
        }
    }

    fn separator(self) -> char {
        match self {
            Self::Windows => '\\',
            Self::MacOs | Self::Linux => '/',
        }
    }

    fn is_separator(self, character: char) -> bool {
        character == '/' || (self == Self::Windows && character == '\\')
    }

    fn same(self, one: &str, other: &str) -> bool {
        match self {
            Self::Linux => one == other,
            Self::Windows | Self::MacOs => one.to_lowercase() == other.to_lowercase(),
        }
    }

    /// The path's root and its names; a drive such as `C:` is its first name.
    fn parts(self, path: &str) -> (Root, Vec<&str>) {
        let leading = path
            .chars()
            .take_while(|&character| self.is_separator(character))
            .count();
        let root = match leading {
            0 => Root::Relative,
            1 => Root::Rooted,
            _ if self == Self::Windows => Root::Unc,
            _ => Root::Rooted,
        };
        let names = path
            .split(|character| self.is_separator(character))
            .filter(|name| !name.is_empty() && *name != ".")
            .collect();
        (root, names)
    }
}

/// What a path starts from, before its names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    /// No separator: relative, or a Windows drive such as `C:`.
    Relative,
    /// One separator.
    Rooted,
    /// Two, on Windows: `\\server\share`.
    Unc,
}

/// `path` with `home` written as the home mark, as `style` compares and
/// writes paths, matched by whole names; none when `path` is not in `home`
/// or `home` names no folder.
pub fn in_home(path: &str, home: &str, style: Style) -> Option<String> {
    let (root, names) = style.parts(path);
    let (home_root, home_names) = style.parts(home);
    let is_in = !home_names.is_empty()
        && root == home_root
        && names.len() >= home_names.len()
        && names
            .iter()
            .zip(&home_names)
            .all(|(name, home)| style.same(name, home));
    if !is_in {
        return None;
    }
    let mut shown = style.mark().to_owned();
    for name in &names[home_names.len()..] {
        shown.push(style.separator());
        shown.push_str(name);
    }
    Some(shown)
}
