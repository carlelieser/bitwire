//! The browser extension's native-messaging host: the relay between the
//! browser's port and the engine's `capture` scope (issue #760,
//! ARCHITECTURE §10.3).

pub mod caller;
pub mod capture;
pub mod codec;
pub mod engine;
pub mod log;
pub mod open;
pub mod protocol;
pub mod relay;
