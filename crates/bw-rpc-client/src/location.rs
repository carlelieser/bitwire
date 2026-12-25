//! Where this user's engine lives (ARCHITECTURE §8.2); `bw_core::location` decides.

use std::io;
use std::path::{Path, PathBuf};

use bw_core::location::{self, Location, Surroundings};
use bw_core::paths::{self, Endpoint};

use crate::Client;

/// A `portable.flag` beside the program is not read: portable mode is not built.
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

/// A relative `explicit` is made absolute, as an engine started from here is
/// given only absolute folders (#519).
pub fn this_user(explicit: Option<&Path>) -> Option<Location> {
    let explicit = explicit.map(|dir| absolute(dir.as_os_str().to_owned()));
    location::locate(&surroundings(), explicit.as_deref())
}

pub fn flagged(explicit: Option<&Path>, config: Option<PathBuf>) -> Option<Location> {
    let surroundings = Surroundings {
        config_dir: config,
        ..surroundings()
    };
    location::locate(&surroundings, explicit)
}

/// In the order a client tries them (ARCHITECTURE §8.2): the recorded endpoint,
/// then where an engine started from here would listen. An untrusted record
/// is refused with [`crate::Distrust`].
pub fn endpoints(data_dir: &Path) -> io::Result<Vec<Endpoint>> {
    let computed = paths::endpoint(data_dir, surroundings().runtime_dir.as_deref());
    Ok(match recorded(data_dir)? {
        Some(recorded) if recorded != computed => vec![recorded, computed],
        _ => vec![computed],
    })
}

pub fn endpoint(data_dir: &Path) -> io::Result<Endpoint> {
    let mut endpoints = endpoints(data_dir)?;
    Ok(endpoints.swap_remove(0))
}

pub async fn connect(data_dir: &Path) -> io::Result<Client> {
    let mut refused = None;
    for endpoint in endpoints(data_dir)? {
        match Client::connect(&endpoint).await {
            Ok(client) => return Ok(client),
            Err(error) if is_absent(&error) => refused = Some(error),
            Err(error) => return Err(error),
        }
    }
    Err(refused.unwrap_or_else(|| io::ErrorKind::NotFound.into()))
}

/// Covers the stale record a stopped engine leaves.
pub fn is_absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

/// Resolved before an engine started from here works in another folder; stays as given if the working folder is gone.
fn absolute(dir: std::ffi::OsString) -> PathBuf {
    let dir = PathBuf::from(dir);
    std::path::absolute(&dir).unwrap_or(dir)
}

fn recorded(data_dir: &Path) -> io::Result<Option<Endpoint>> {
    match crate::trust::read(data_dir, paths::ENDPOINT_RECORD) {
        Ok(text) => Ok(Endpoint::from_record(&text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
