//! Operating-system adapters: credentials, notifications, power, network environment.

mod net_env;

pub use net_env::{OsNetEnv, Routes, SystemRoutes};
