//! What the pickers give the windows: the path as text, or word that it isn't
//! valid text. Such a path is never rewritten to fit, as a rewritten one names
//! another place (#617).

use std::path::PathBuf;

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Picked {
    Chosen {
        path: String,
    },
    NotUnicode,
}

impl Picked {
    pub fn of(path: PathBuf) -> Self {
        path.into_os_string()
            .into_string()
            .map_or(Self::NotUnicode, |path| Self::Chosen { path })
    }
}
