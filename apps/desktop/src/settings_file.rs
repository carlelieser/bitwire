//! Setting `config.toml` aside so the engine starts on its default settings
//! (FEATURES §5 "Engine connection"). The file is renamed, never rewritten.
//! When the config folder is the data folder (macOS, and any `--data-dir`),
//! it is renamed only through the data folder's handle, once the folder
//! passes the shell's own check (A-160 Q3); a config folder of its own is
//! not the data folder, and goes by its path.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use bw_core::paths;
use bw_private::CheckedFolder;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::session;

const SET_ASIDE: &str = "config.toml.broken-";
const SECONDS_PER_DAY: u64 = 86_400;

/// The folder `config.toml` is renamed in: the data folder as the shell
/// checked it, or a config folder of its own, by its path.
#[derive(Debug)]
enum Place {
    Checked(CheckedFolder),
    Own(PathBuf),
}

impl Place {
    fn of(config_dir: &Path, data_dir: &Path) -> io::Result<Self> {
        if config_dir == data_dir {
            Ok(Self::Checked(CheckedFolder::open(data_dir)?))
        } else {
            Ok(Self::Own(config_dir.to_owned()))
        }
    }

    /// Whether `name` is a file; in the checked folder, one of the user's.
    fn has_file(&self, name: &str) -> bool {
        match self {
            Self::Checked(folder) => folder.open_file(name).is_ok(),
            Self::Own(dir) => dir.join(name).is_file(),
        }
    }

    fn is_free(&self, name: &str) -> bool {
        match self {
            Self::Checked(folder) => matches!(folder.exists(name), Ok(false)),
            Self::Own(dir) => !dir.join(name).exists(),
        }
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        match self {
            Self::Checked(folder) => folder.rename(from, to),
            Self::Own(dir) => std::fs::rename(dir.join(from), dir.join(to)),
        }
    }
}

/// A `config.toml` that was renamed to `saved`.
#[derive(Debug)]
pub struct SetAside {
    original: PathBuf,
    saved: String,
    place: Place,
}

impl SetAside {
    pub fn saved_name(&self) -> String {
        self.saved.clone()
    }

    /// Gives the file its name back, when the engine still would not start.
    pub fn put_back(self) -> Result<(), String> {
        self.place
            .rename(&self.saved, paths::CONFIG_FILE)
            .map_err(|error| format!("Bitwire can't put {} back: {error}.", self.original.display()))
    }
}

/// Renames `config.toml` in the config folder to `config.toml.broken-{date}`,
/// numbered when that name is taken so an earlier file is never replaced;
/// through the checked data folder when the config folder is `data_dir`.
pub fn set_aside(config_dir: &Path, data_dir: &Path, date: &str) -> Result<SetAside, String> {
    let original = paths::config_file(config_dir);
    let cannot = |error: io::Error| format!("Bitwire can't rename {}: {error}.", original.display());
    let place = Place::of(config_dir, data_dir).map_err(cannot)?;
    if !place.has_file(paths::CONFIG_FILE) {
        return Err(format!(
            "There is no {} to set aside; the invalid setting is not in a file.",
            original.display()
        ));
    }
    let saved = free_name(&place, date);
    place.rename(paths::CONFIG_FILE, &saved).map_err(cannot)?;
    Ok(SetAside {
        original,
        saved,
        place,
    })
}

fn free_name(place: &Place, date: &str) -> String {
    let first = format!("{SET_ASIDE}{date}");
    let numbered = (2..).map(|number| format!("{SET_ASIDE}{date}-{number}"));
    std::iter::once(first)
        .chain(numbered)
        .find(|name| place.is_free(name))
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
