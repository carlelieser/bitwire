//! Operating-system adapters: credentials, notifications, power, network environment.

// An engine's stderr may be a pipe nobody reads; it says what it must through its warnings.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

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
