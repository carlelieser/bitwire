//! Showing the engine's data folder in the file manager.

use std::path::PathBuf;

use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::session;

/// Reveals the data folder, which the shell resolves itself so the page
/// cannot ask for any other path.
#[tauri::command]
pub fn reveal_data_folder(app: AppHandle) -> Result<(), String> {
    let folder = existing_folder(session::data_dir()?)?;
    app.opener()
        .reveal_item_in_dir(folder)
        .map_err(|error| format!("Bitwire can't show the data folder: {error}."))
}

fn existing_folder(folder: PathBuf) -> Result<PathBuf, String> {
    if folder.is_dir() {
        return Ok(folder);
    }
    Err(format!("The data folder {} doesn't exist yet.", folder.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_exists_is_revealed() {
        let folder = std::env::temp_dir();
        assert_eq!(existing_folder(folder.clone()), Ok(folder));
    }

    #[test]
    fn a_missing_folder_is_named_in_the_failure() {
        let missing = std::env::temp_dir().join("bitwire-no-such-data-folder");
        let failure = existing_folder(missing).unwrap_err();
        assert!(failure.contains("bitwire-no-such-data-folder"), "{failure}");
    }

    #[test]
    fn a_file_is_not_a_data_folder() {
        let file = std::env::current_exe().unwrap();
        assert!(existing_folder(file).is_err());
    }
}
