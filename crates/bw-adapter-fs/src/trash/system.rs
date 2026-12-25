//! On macOS the system's file manager trashes, since the `trash` crate does
//! not say where a trashed file went.

#[cfg(target_os = "macos")]
pub use macos::{give_back, take};
#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
pub use restorable::{give_back, take};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(windows, all(unix, not(target_vendor = "apple"), not(target_os = "android"))))]
mod restorable;
