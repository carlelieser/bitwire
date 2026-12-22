//! Where this user's engine lives, as every Bitwire program reads it from
//! its own process (ARCHITECTURE §8.2): `bitwired`, the desktop shell, and
//! the CLI call these, and `bw_core::location` decides.

use std::path::{Path, PathBuf};

use bw_core::location::{self, Location, Surroundings};
use bw_core::paths::{self, Endpoint};

/// Beside the program, it makes the program portable (F-7.2).
const PORTABLE_FLAG: &str = "portable.flag";

/// The variables, platform folders, and portable flag of this process.
pub fn surroundings() -> Surroundings {
    Surroundings {
        moved: std::env::var_os("BITWIRE_DATA_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
        portable: portable_dir(),
        data_base: dirs::data_local_dir(),
        config_base: dirs::config_dir(),
        runtime_dir: std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
    }
}

/// The engine of this user, or of `explicit` when a `--data-dir` names one.
pub fn this_user(explicit: Option<&Path>) -> Option<Location> {
    location::locate(&surroundings(), explicit)
}

/// Where the engine of `data_dir` listens: what the running engine
/// recorded, else where an engine started from this process would.
pub fn endpoint(data_dir: &Path) -> Endpoint {
    recorded(data_dir).unwrap_or_else(|| paths::endpoint(data_dir, surroundings().runtime_dir.as_deref()))
}

fn recorded(data_dir: &Path) -> Option<Endpoint> {
    let text = std::fs::read_to_string(paths::endpoint_record(data_dir)).ok()?;
    Endpoint::from_record(&text)
}

fn portable_dir() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let dir = program.parent()?;
    dir.join(PORTABLE_FLAG).is_file().then(|| dir.to_owned())
}
