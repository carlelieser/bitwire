//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod config_change;
mod config_round_trip;
mod config_show;
mod console;
mod crash_reports;
mod detach;
mod global_options;
mod inherit;
mod location;
#[cfg(unix)]
mod ls;
mod process;
mod real_engine;
#[cfg(unix)]
mod reference;
#[cfg(unix)]
mod show;
mod start;
mod start_pace;
mod start_wait;
mod support;
