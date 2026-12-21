//! Setting `config.toml` aside so the engine starts on its default settings
//! (FEATURES §5 "Engine connection"). The file is renamed, never rewritten.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bw_core::paths;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::session;

const SET_ASIDE: &str = "config.toml.broken-";
const SECONDS_PER_DAY: u64 = 86_400;

/// A `config.toml` that was renamed to `saved`.
#[derive(Debug)]
pub struct SetAside {
    original: PathBuf,
    saved: PathBuf,
}

impl SetAside {
    pub fn saved_name(&self) -> String {
        self.saved
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Gives the file its name back, when the engine still would not start.
    pub fn put_back(self) -> Result<(), String> {
        std::fs::rename(&self.saved, &self.original)
            .map_err(|error| format!("Bitwire can't put {} back: {error}.", self.original.display()))
    }
}

/// Renames `config.toml` in the config folder to `config.toml.broken-{date}`,
/// numbered when that name is taken so an earlier file is never replaced.
pub fn set_aside(config_dir: &Path, date: &str) -> Result<SetAside, String> {
    let original = paths::config_file(config_dir);
    if !original.is_file() {
        return Err(format!(
            "There is no {} to set aside; the invalid setting is not in a file.",
            original.display()
        ));
    }
    let saved = free_name(config_dir, date);
    std::fs::rename(&original, &saved)
        .map_err(|error| format!("Bitwire can't rename {}: {error}.", original.display()))?;
    Ok(SetAside { original, saved })
}

fn free_name(config_dir: &Path, date: &str) -> PathBuf {
    let first = config_dir.join(format!("{SET_ASIDE}{date}"));
    let numbered = (2..).map(|number| config_dir.join(format!("{SET_ASIDE}{date}-{number}")));
    std::iter::once(first)
        .chain(numbered)
        .find(|path| !path.exists())
        .expect("an endless count")
}

/// Today in UTC as `YYYY-MM-DD`.
pub fn today() -> String {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    date_of(since_epoch.as_secs() / SECONDS_PER_DAY)
}

/// The civil date `days` after 1970-01-01.
fn date_of(days: u64) -> String {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Reveals a file set aside by [`set_aside`]. The page names it and the
/// shell looks in the config folder, so the page cannot ask for any other path.
#[tauri::command]
pub fn reveal_set_aside_settings(app: AppHandle, name: String) -> Result<(), String> {
    let file = set_aside_file(&session::folders()?.config, &name)?;
    app.opener()
        .reveal_item_in_dir(file)
        .map_err(|error| format!("Bitwire can't show {name}: {error}."))
}

fn set_aside_file(config_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let file = config_dir.join(name);
    let is_set_aside = name.starts_with(SET_ASIDE) && file.parent() == Some(config_dir);
    if is_set_aside && file.is_file() {
        return Ok(file);
    }
    Err(format!("{name} is not a settings file Bitwire set aside."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_since_the_epoch_are_civil_dates() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(11_016), "2000-02-29");
        assert_eq!(date_of(20_808), "2026-12-21");
    }

    #[test]
    fn only_files_set_aside_in_the_config_folder_are_revealed() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("config.toml.broken-2026-12-21"), "x").expect("write");
        std::fs::write(dir.path().join("other"), "x").expect("write");

        assert!(set_aside_file(dir.path(), "config.toml.broken-2026-12-21").is_ok());
        assert!(set_aside_file(dir.path(), "other").is_err());
        assert!(set_aside_file(dir.path(), "config.toml.broken-/../other").is_err());
    }
}
