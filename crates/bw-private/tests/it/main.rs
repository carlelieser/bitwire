//! One test binary for the crate (CONTRIBUTING.md, "Tests").

mod acl;
mod check;
mod config_list;
mod entries;
mod long_path;
mod modes;
mod private_group;
mod support;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;
