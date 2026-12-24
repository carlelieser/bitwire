//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod contracts;
mod fake_swarm;
mod fake_swarm_peers;
mod fault_server;
mod fuzz_smoke;
mod manual_clock;
mod memory_storage;
mod server_counts;
mod support;
mod torrent_builder;
