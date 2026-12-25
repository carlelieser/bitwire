//! What the folder and file pickers give the windows: the path as text, or
//! word that it isn't valid text. Such a path is never rewritten to fit, as
//! a rewritten one names another place (#617, P-146).

use std::path::PathBuf;

use serde::Serialize;

/// A picker's answer; a cancelled pick gives none.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Picked {
    Chosen {
        path: String,
    },
    /// Its name, or the name of a folder above it, isn't valid text: no
    /// path goes on.
    NotUnicode,
}

impl Picked {
    pub fn of(path: PathBuf) -> Self {
        path.into_os_string()
            .into_string()
            .map_or(Self::NotUnicode, |path| Self::Chosen { path })
    }
}
