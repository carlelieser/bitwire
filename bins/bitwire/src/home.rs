//! The home folder as lines write it: `~` for the person's own.

use bw_core::own_path::{Style, in_home};

/// How Windows writes the home folder, which these lines write as `~`.
const WINDOWS_HOME: &str = "%USERPROFILE%";

/// Where the person's home folder is, and how this platform writes paths.
#[derive(Clone, Debug)]
pub struct Home {
    path: Option<String>,
    style: Style,
}

impl Home {
    /// This machine's.
    pub fn system() -> Self {
        let path = std::env::home_dir().and_then(|home| home.to_str().map(str::to_owned));
        Self {
            path,
            style: Style::HOST,
        }
    }

    /// A home folder at `path`, written as `style` does.
    pub fn at(path: impl Into<String>, style: Style) -> Self {
        Self {
            path: Some(path.into()),
            style,
        }
    }

    /// `folder` with the home folder written as `~`.
    pub fn shown(&self, folder: &str) -> String {
        let shown = self
            .path
            .as_deref()
            .and_then(|home| in_home(folder, home, self.style));
        shown.map_or_else(|| folder.to_owned(), |shown| shown.replacen(WINDOWS_HOME, "~", 1))
    }
}
