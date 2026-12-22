//! Operating-system adapters: credentials, notifications, power, network environment.

mod keychain;
mod net_env;
mod policy;

pub use keychain::Keychain;
pub use net_env::{OsNetEnv, Routes, SystemRoutes};
#[cfg(windows)]
pub use policy::WindowsPolicy;
pub use policy::{
    NoPolicy, OsPolicy, PlistPolicy, RegistryContents, RegistryValue, TomlPolicy, from_registry,
};
