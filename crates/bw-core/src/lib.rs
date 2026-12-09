//! Domain types, job state machine, and port traits. No async runtime, no I/O.

pub mod checksum;
pub mod ids;
pub mod job;
pub mod locator;
pub mod path;
pub mod ports;
pub mod request;
pub mod time;
pub mod validator;
