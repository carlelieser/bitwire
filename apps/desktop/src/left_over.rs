//! A `config.toml` in the data folder that the engine does not read (FEATURES
//! §5 "Settings"): on Linux and Windows the config folder is not the data folder.

use serde::Serialize;
use std::path::PathBuf;

use crate::link::Folders;
use crate::session;

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOver {
    pub found: PathBuf,
    pub read_from: PathBuf,
}

pub fn find(folders: &Folders) -> Option<LeftOver> {
    let found = Folders::in_data(folders.data.clone()).config_file();
    let is_left_over = folders.data != folders.config && found.is_file();
    is_left_over.then(|| LeftOver {
        found,
        read_from: folders.config_file(),
    })
}

#[tauri::command]
pub fn left_over_settings() -> Result<Option<LeftOver>, String> {
    Ok(find(&session::folders()?))
}
