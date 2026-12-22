//! Operating-system adapters: credentials, notifications, power, network environment.

mod keychain;
mod net_env;

pub use keychain::Keychain;
pub use net_env::{OsNetEnv, Routes, SystemRoutes};
