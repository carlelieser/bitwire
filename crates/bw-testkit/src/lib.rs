// The one library that may print: it runs only in tests and benchmarks,
// whose output a person reads.
#![allow(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

pub mod bench;
pub mod contract;
pub mod executable;
pub mod fakes;
pub mod fuzz;
pub mod fuzz_smoke;
pub mod plugin_fixture;
pub mod server;
pub mod torrent;
