//! Domain types, job state machine, and port traits. No async runtime, no I/O.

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
pub mod locator;
pub mod log;
pub mod path;
pub mod paths;
pub mod ports;
pub mod request;
pub mod request_rules;
pub mod retention;
pub mod scheduler;
pub mod search;
pub mod segment;
pub mod sidecar;
pub mod time;
pub mod units;
pub mod validator;
