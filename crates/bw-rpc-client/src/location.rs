//! Where this user's engine lives, as every Bitwire program reads it from
//! its own process (ARCHITECTURE §8.2): `bitwired`, the desktop shell, and
//! the CLI call these, and `bw_core::location` decides.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::location::{self, Location, Surroundings};
use bw_core::paths::{self, Endpoint};

use crate::Client;

/// The data folder as a client process checked it itself, for the files a
/// client keeps there (ARCHITECTURE §9.1): the shell's own.
pub use bw_private::CheckedFolder;

/// The variables and platform folders of this process. A `portable.flag`
/// beside the program is not read: portable mode (F-7.2) is not built.
pub fn surroundings() -> Surroundings {
    Surroundings {
        moved: std::env::var_os("BITWIRE_DATA_DIR")
            .filter(|dir| !dir.is_empty())
            .map(absolute),
        data_base: dirs::data_local_dir(),
        config_base: dirs::config_dir(),
        runtime_dir: std::env::var_os("XDG_RUNTIME_DIR")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
        config_dir: None,
        listening: None,
    }
}

/// The engine of this user, or of `explicit` when a `--data-dir` names one.
pub fn this_user(explicit: Option<&Path>) -> Option<Location> {
    location::locate(&surroundings(), explicit)
}

/// The engine `bitwired`'s flags name: `--data-dir` as [`this_user`]
/// reads it, and `config` from `--config-dir` over the rest.
pub fn flagged(explicit: Option<&Path>, config: Option<PathBuf>) -> Option<Location> {
    let surroundings = Surroundings {
        config_dir: config,
        ..surroundings()
    };
    location::locate(&surroundings, explicit)
}

/// Where the engine of `data_dir` may listen, in the order a client tries
/// them (ARCHITECTURE §8.2): what the running engine recorded, then where
/// an engine started from this process would listen.
pub fn endpoints(data_dir: &Path) -> Vec<Endpoint> {
    let computed = paths::endpoint(data_dir, surroundings().runtime_dir.as_deref());
    match recorded(data_dir) {
        Some(recorded) if recorded != computed => vec![recorded, computed],
        _ => vec![computed],
    }
}

/// Where the engine of `data_dir` is said to listen: the first of
/// [`endpoints`], the record when there is one.
pub fn endpoint(data_dir: &Path) -> Endpoint {
    let mut endpoints = endpoints(data_dir);
    endpoints.swap_remove(0)
}

/// A connection to the engine of `data_dir` on the first of [`endpoints`]
/// where one listens; when none does, the last refusal.
pub async fn connect(data_dir: &Path) -> io::Result<Client> {
    let mut refused = None;
    for endpoint in endpoints(data_dir) {
        match Client::connect(&endpoint).await {
            Ok(client) => return Ok(client),
            Err(error) if is_absent(&error) => refused = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(refused.unwrap_or_else(|| io::ErrorKind::NotFound.into()))
}

/// No engine listens there: its socket is gone, or nothing accepts on it,
/// as for a record an engine that has stopped left.
pub fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

/// A relative `BITWIRE_DATA_DIR` is read against this process's working
/// folder, as a relative `--data-dir` is, before an engine started from
/// here works in another; one whose working folder is gone stays as given.
fn absolute(dir: std::ffi::OsString) -> PathBuf {
    let dir = PathBuf::from(dir);
    std::path::absolute(&dir).unwrap_or(dir)
}

fn recorded(data_dir: &Path) -> Option<Endpoint> {
    let text = std::fs::read_to_string(paths::endpoint_record(data_dir)).ok()?;
    Endpoint::from_record(&text)
}
