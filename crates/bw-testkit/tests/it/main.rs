//! The integration tests: one test binary for the crate, one module per
//! file (CONTRIBUTING.md, "Tests").

mod bench_server;
mod contracts;
mod fake_swarm;
mod fake_swarm_durable;
mod fake_swarm_peers;
mod fake_swarm_refetch;
mod fake_swarm_stall;
mod fake_swarm_store;
mod fault_server;
mod fuzz_smoke;
mod manual_clock;
mod memory_storage;
mod server_counts;
mod support;
mod torrent_builder;
