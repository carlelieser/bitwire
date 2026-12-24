//! The plugin host (ARCHITECTURE §11, PLUGINS.md): plugin packages and
//! their manifests, and the Wasmtime sandbox their components run in.

pub mod activity;
pub mod broker;
pub mod fuzz;
pub mod host;
pub mod lifecycle;
pub mod logs;
pub mod manifest;
pub mod package;
pub mod wit;
