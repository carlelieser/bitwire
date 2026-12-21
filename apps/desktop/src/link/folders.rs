//! The engine's folders for this user (ARCHITECTURE §8.2).

use std::ffi::OsString;
use std::path::PathBuf;

use bw_core::paths;

/// Where the engine keeps its files and where it reads `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Folders {
    /// Both in `data`, as `bitwired --data-dir` alone does.
    pub fn in_data(data: PathBuf) -> Self {
        Self {
            config: data.clone(),
            data,
        }
    }

    /// `BITWIRE_DATA_DIR` moves everything into it, as for `bitwired --data-dir`;
    /// else the platform's per-user folders.
    pub fn per_user() -> Option<Self> {
        let moved = std::env::var_os("BITWIRE_DATA_DIR");
        Self::resolve(moved, dirs::data_local_dir(), dirs::config_dir())
    }

    fn resolve(
        moved: Option<OsString>,
        data_base: Option<PathBuf>,
        config_base: Option<PathBuf>,
    ) -> Option<Self> {
        if let Some(dir) = moved {
            return Some(Self::in_data(PathBuf::from(dir)));
        }
        Some(Self {
            data: paths::data_dir(&data_base?),
            config: paths::config_dir(&config_base?),
        })
    }

    pub fn config_file(&self) -> PathBuf {
        paths::config_file(&self.config)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn a_moved_data_folder_holds_the_config_file_too() {
        let moved = Some(OsString::from("/portable"));

        let folders = Folders::resolve(moved, Some("/data".into()), Some("/config".into()));

        assert_eq!(folders, Some(Folders::in_data("/portable".into())));
    }

    #[test]
    fn the_config_file_is_in_the_config_folder_of_the_platform() {
        let folders = Folders::resolve(None, Some("/data".into()), Some("/config".into())).expect("folders");

        let name = if cfg!(any(target_os = "macos", windows)) {
            "Bitwire"
        } else {
            "bitwire"
        };
        assert_eq!(folders.data, Path::new("/data").join(name));
        assert_eq!(
            folders.config_file(),
            Path::new("/config").join(name).join("config.toml")
        );
    }

    #[test]
    fn without_a_platform_folder_there_are_no_folders() {
        assert_eq!(Folders::resolve(None, None, Some("/config".into())), None);
        assert_eq!(Folders::resolve(None, Some("/data".into()), None), None);
    }
}
