//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

#[cfg(unix)]
mod add;
#[cfg(unix)]
mod add_batches;
#[cfg(unix)]
mod add_duplicate;
#[cfg(unix)]
mod add_flags;
#[cfg(unix)]
mod add_folder;
#[cfg(unix)]
mod add_follow;
#[cfg(unix)]
mod add_full;
mod add_real;
#[cfg(unix)]
mod add_timeout;
mod completions;
#[cfg(unix)]
mod config_bad_reply;
mod config_change;
mod config_documents;
#[cfg(unix)]
mod config_earlier_engine;
#[cfg(unix)]
mod config_folder_refusal;
#[cfg(unix)]
mod config_not_private;
mod config_pairs;
mod config_round_trip;
mod config_show;
mod console;
#[cfg(unix)]
mod control;
#[cfg(unix)]
mod control_report;
mod crash_reports;
mod detach;
#[cfg(unix)]
mod earlier_engine;
#[cfg(unix)]
mod engine;
#[cfg(unix)]
mod exit_codes;
mod exit_mapping;
#[cfg(unix)]
mod get;
#[cfg(unix)]
mod get_cancel;
mod global_options;
mod inherit;
#[cfg(unix)]
mod integrate;
#[cfg(unix)]
mod limit;
mod location;
#[cfg(unix)]
mod ls;
mod process;
#[cfg(unix)]
mod queue;
mod real_engine;
#[cfg(unix)]
mod reference;
#[cfg(unix)]
mod rm;
#[cfg(unix)]
mod rm_failures;
#[cfg(unix)]
mod show;
mod start;
mod start_named;
mod start_pace;
mod start_trusted;
mod start_wait;
mod support;
#[cfg(unix)]
mod watch;
#[cfg(unix)]
mod watch_view;
