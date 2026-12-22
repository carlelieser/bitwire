//! Domain types, job state machine, and port traits. No async runtime, no I/O.

// An engine's stderr may be a pipe nobody reads; it says what it must through its warnings.
#![cfg_attr(
    not(test),
    deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)
)]

pub mod api;
pub mod bandwidth;
pub mod category;
pub mod checksum;
pub mod dotted;
pub mod exit;
pub mod filename;
pub mod ids;
pub mod insecure_hosts;
pub mod job;
pub mod limit_rules;
pub mod location;
pub mod locator;
pub mod log;
pub mod path;
pub mod paths;
pub mod ports;
pub mod request;
pub mod request_rules;
pub mod response;
pub mod scheduler;
pub mod search;
pub mod segment;
pub mod setting_rules;
pub mod sidecar;
pub mod time;
pub mod units;
pub mod validator;
