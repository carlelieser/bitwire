//! Each test installs the process's panic hook; cargo-nextest runs every
//! test in a process of its own, so no two tests share one.

mod cap;
mod channel;
mod checked;
mod fatal;
mod hook;
mod location;
mod runs;
mod saved;
mod starts;
mod support;
mod symbols;
#[cfg(unix)]
mod unkept;
