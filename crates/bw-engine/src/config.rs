use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_adapter_os::OsPolicy;
use bw_core::location::{self, Location, Surroundings};
use bw_core::own_path::{Home, Roots};
use bw_core::paths::Endpoint;
use bw_core::ports::PolicyPort;

use crate::layers;

#[derive(Clone)]
pub struct EngineConfig {
    pub(crate) location: Location,
    /// The built-in default of `storage.default_dir`; must be absolute.
    pub download_dir: PathBuf,
    pub settings_flags: Vec<(String, String)>,
    /// The `BITWIRE_*` variables the settings layer reads: the process's own
    /// unless replaced. No other variable is kept.
    pub environment: Vec<(String, OsString)>,
    pub policy: Arc<dyn PolicyPort>,
    /// Private to the crate, as it decides what the log writes as `~`.
    pub(crate) home: Home,
}

/// Leaves out values and every other folder, which can name the account.
impl std::fmt::Debug for EngineConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let flags: Vec<&str> = self.settings_flags.iter().map(|(key, _)| key.as_str()).collect();
        let variables: Vec<&str> = self.environment.iter().map(|(name, _)| name.as_str()).collect();
        formatter
            .debug_struct("EngineConfig")
            .field("roots", &self.roots())
            .field("settings_flags", &flags)
            .field("environment", &variables)
            .finish_non_exhaustive()
    }
}

impl EngineConfig {
    pub fn at(location: Location) -> Self {
        let download_dir = dirs::download_dir().unwrap_or_else(|| location.data().join("Downloads"));
        Self {
            location,
            download_dir,
            settings_flags: Vec::new(),
            environment: layers::settings_variables(std::env::vars_os()),
            policy: Arc::new(OsPolicy::system()),
            home: Home::new(dirs::home_dir()),
        }
    }

    pub fn location(&self) -> &Location {
        &self.location
    }

    pub fn data_dir(&self) -> &Path {
        self.location.data()
    }

    pub fn config_dir(&self) -> &Path {
        self.location.config()
    }

    pub fn endpoint(&self) -> &Endpoint {
        self.location.endpoint()
    }

    /// The only paths the engine's lines name.
    pub fn roots(&self) -> Roots {
        Roots::new(&self.location, self.home.clone())
    }

    pub fn for_data_dir(data_dir: PathBuf) -> Self {
        let location = location::locate(&Surroundings::default(), Some(&data_dir));
        Self::at(location.expect("a data folder is a location"))
    }

    pub fn for_folders(data_dir: PathBuf, config_dir: PathBuf) -> Self {
        let surroundings = Surroundings {
            config_dir: Some(config_dir),
            ..Surroundings::default()
        };
        let location = location::locate(&surroundings, Some(&data_dir));
        Self::at(location.expect("a data folder is a location"))
    }

    #[cfg(feature = "test-support")]
    pub fn for_home(location: Location, home: Home) -> Self {
        Self {
            home,
            ..Self::at(location)
        }
    }

    #[must_use]
    pub fn with_policy(mut self, policy: Arc<dyn PolicyPort>) -> Self {
        self.policy = policy;
        self
    }
}
