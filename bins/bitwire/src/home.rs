use bw_core::own_path::{Style, in_home};

/// How Windows writes the home folder, which these lines write as `~`.
const WINDOWS_HOME: &str = "%USERPROFILE%";

#[derive(Clone, Debug)]
pub struct Home {
    path: Option<String>,
    style: Style,
}

impl Home {
    pub fn system() -> Self {
        let path = std::env::home_dir().and_then(|home| home.to_str().map(str::to_owned));
        Self {
            path,
            style: Style::HOST,
        }
    }

    pub fn at(path: impl Into<String>, style: Style) -> Self {
        Self {
            path: Some(path.into()),
            style,
        }
    }

    pub fn shown(&self, folder: &str) -> String {
        let shown = self
            .path
            .as_deref()
            .and_then(|home| in_home(folder, home, self.style));
        shown.map_or_else(|| folder.to_owned(), |shown| shown.replacen(WINDOWS_HOME, "~", 1))
    }
}
