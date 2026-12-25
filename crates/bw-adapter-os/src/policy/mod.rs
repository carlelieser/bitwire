//! `PolicyPort` from where each system keeps managed settings
//! (ARCHITECTURE §12.4): a TOML file, a managed preferences file, or the
//! registry.

mod file;
mod plist;
mod registry;
#[cfg(any(windows, test))]
mod wide;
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
/// app's bundle identifier in for the whole device. A profile installed for
/// one user is written under that user's name and is not read.
#[cfg(target_os = "macos")]
fn system_reader() -> Box<dyn PolicyPort> {
    let path = "/Library/Managed Preferences/io.github.carlelieser.bitwire.plist";
    Box::new(PlistPolicy::new(path.into()))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn system_reader() -> Box<dyn PolicyPort> {
    Box::new(TomlPolicy::new(toml_location(std::env::consts::OS).into()))
}

/// Where a system that keeps the policy in a TOML file has it: FreeBSD keeps
/// configuration of what it does not ship under `/usr/local/etc`.
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn toml_location(os: &str) -> &'static str {
    match os {
        "freebsd" => "/usr/local/etc/bitwire/policy.toml",
        _ => "/etc/bitwire/policy.toml",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freebsd_keeps_the_policy_under_usr_local_and_linux_under_etc() {
        assert_eq!(toml_location("freebsd"), "/usr/local/etc/bitwire/policy.toml");
        assert_eq!(toml_location("linux"), "/etc/bitwire/policy.toml");
    }
}
