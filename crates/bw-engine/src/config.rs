//! Where an engine keeps its files and listens, what settings it is given,
//! and whose home folder its lines write as `~`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bw_adapter_os::OsPolicy;
use bw_core::location::{self, Location, Surroundings};
use bw_core::own_path::{Home, Roots};
use bw_core::paths::Endpoint;
use bw_core::ports::PolicyPort;

use crate::layers;

/// Where an engine keeps its files and listens.
#[derive(Clone)]
pub struct EngineConfig {
    /// Its folders and endpoint, as only `location::locate` makes them:
    /// the engine's roots, which its lines name (A-141).
    pub(crate) location: Location,
    /// The built-in default of `storage.default_dir`; must be absolute.
    pub download_dir: PathBuf,
    /// `--set <key>=<value>`, the settings layer under the managed policy.
    pub settings_flags: Vec<(String, String)>,
    /// The `BITWIRE_*` variables the settings layer reads: the process's own
    /// unless replaced. No other variable is kept.
    pub environment: Vec<(String, OsString)>,
    /// Where the managed policy is read from (ARCHITECTURE §12.4): the
    /// machine's own unless replaced.
    pub policy: Arc<dyn PolicyPort>,
    /// The person's home folder, which the engine's log lines write as `~`.
    /// Private to the crate, as it decides what the log spells out: the
    /// platform's, except in a test that builds one with
    /// [`EngineConfig::for_home`].
    pub(crate) home: Home,
}

/// Names its roots as the log does, the flags' keys and the variables'
/// names without their values, and no other folder, which can name the
/// account.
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
    /// An engine at `location` (`bw_core::location`), under the machine's
    /// managed policy, with the platform's downloads folder as default.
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

    /// Its folders and endpoint, as `bw_core::location` names them.
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// The data folder.
    pub fn data_dir(&self) -> &Path {
        self.location.data()
    }

    /// Where `config.toml` is read from.
    pub fn config_dir(&self) -> &Path {
        self.location.config()
    }

    pub fn endpoint(&self) -> &Endpoint {
        self.location.endpoint()
    }

    /// The engine's own roots, the only paths its lines name (A-123).
    pub fn roots(&self) -> Roots {
        Roots::new(&self.location, self.home.clone())
    }

    /// An engine with everything in `data_dir`, its endpoint included, as
    /// tests and embedders run one; it records where it listens.
    pub fn for_data_dir(data_dir: PathBuf) -> Self {
        let location = location::locate(&Surroundings::default(), Some(&data_dir));
        Self::at(location.expect("a data folder is a location"))
    }

    /// An engine with its data in `data_dir` and `config.toml` read from
    /// `config_dir`, as `--data-dir` and `--config-dir` together say.
    pub fn for_folders(data_dir: PathBuf, config_dir: PathBuf) -> Self {
        let surroundings = Surroundings {
            config_dir: Some(config_dir),
            ..Surroundings::default()
        };
        let location = location::locate(&surroundings, Some(&data_dir));
        Self::at(location.expect("a data folder is a location"))
    }

    /// An engine at `location` whose home folder is `home`, for a test that
    /// puts both in a temporary folder; no release build has it.
    #[cfg(feature = "test-support")]
    pub fn for_home(location: Location, home: Home) -> Self {
        Self {
            home,
            ..Self::at(location)
        }
    }

    /// The same engine reading its managed policy from `policy`.
    #[must_use]
    pub fn with_policy(mut self, policy: Arc<dyn PolicyPort>) -> Self {
        self.policy = policy;
        self
    }
}
