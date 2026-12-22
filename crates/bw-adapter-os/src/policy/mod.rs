//! `PolicyPort` from where each system keeps managed settings
//! (ARCHITECTURE §12.4): a TOML file, a managed preferences file, or the
//! registry.

mod file;
mod plist;
mod registry;
#[cfg(windows)]
mod windows;

use bw_core::ports::{ManagedPolicy, PolicyError, PolicyPort};

pub use file::TomlPolicy;
pub use plist::PlistPolicy;
pub use registry::{RegistryContents, RegistryValue, from_registry};

#[cfg(windows)]
pub use windows::WindowsPolicy;

/// A machine with no managed policy.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoPolicy;

impl PolicyPort for NoPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        Ok(None)
    }
}

/// The policy of the system the engine runs on.
#[derive(Debug)]
pub struct OsPolicy {
    reader: Box<dyn PolicyPort>,
}

impl OsPolicy {
    pub fn system() -> Self {
        Self {
            reader: system_reader(),
        }
    }
}

impl PolicyPort for OsPolicy {
    fn read(&self) -> Result<Option<ManagedPolicy>, PolicyError> {
        self.reader.read()
    }
}

#[cfg(windows)]
fn system_reader() -> Box<dyn PolicyPort> {
    Box::new(WindowsPolicy::new())
}

/// The file macOS keeps the preferences a profile manages for the desktop
/// app's bundle identifier in.
#[cfg(target_os = "macos")]
fn system_reader() -> Box<dyn PolicyPort> {
    let path = "/Library/Managed Preferences/io.github.carlelieser.bitwire.plist";
    Box::new(PlistPolicy::new(path.into()))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_reader() -> Box<dyn PolicyPort> {
    Box::new(TomlPolicy::new("/etc/bitwire/policy.toml".into()))
}
