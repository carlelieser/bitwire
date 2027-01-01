//! Unix only: it speaks the engine's RPC over the engine's Unix socket.

use crate::Failure;

#[cfg(unix)]
mod public;
#[cfg(unix)]
mod runs;

pub(crate) const HELP: &str = r#"usage: cargo xtask bench <scenario>        (Unix only)
  p1    NFR-P1: 10 GiB over TLS 1.3, 16 connections, on a loopback link shaped to 1 Gbit/s;
        throughput over the middle 60 s
  p3    NFR-P3: p1's run with a SHA-256 checksum; engine CPU over the middle 60 s
  idle  NFR-P4 and NFR-P5: no jobs; 60 s to settle, then engine CPU and peak RSS over 60 s
  p9    NFR-P9: p1's run; bytes the whole engine process wrote over bytes the server sent
  public  SPEC §8 / P-81: downloads every host in a host-list file (default
          bench/public-hosts.txt, one https URL per line) with both Bitwire and
          Chrome, alternating over 3 rounds, and reports the median ratio.
          Needs a release build of bitwired, node with the playwright package,
          and curl; see bench/README.md.

It runs bitwired and bw-bench-server from the release folder of CARGO_TARGET_DIR (or target),
which it does not build. Build them in two invocations: one build of both unifies their features
and changes the engine under test (bench/README.md). A binary older than the newest commit that
changed source is named on every row it measures.
The loopback link shapes body bytes to 1 Gbit/s, which is easier than SPEC 6.1's 1 Gbit/s Ethernet,
where a TLS payload tops out near 941 Mbit/s.
The engine runs with --set tls.insecure_hosts=127.0.0.1, so it takes the bench server's
certificate unchecked, and every result line says so. Results are printed and appended to
bench/results/v0.1.md.

       cargo xtask bench [--record <machine>] [--compare <machine>]
runs the workspace's benches instead (bench/README.md)."#;

const SCENARIOS: &[&str] = &["p1", "p3", "idle", "p9"];

pub(crate) fn is_scenario(name: &str) -> bool {
    SCENARIOS.contains(&name)
}

#[cfg(unix)]
pub(crate) fn run(name: &str) -> Result<(), Failure> {
    runs::run(name)
}

#[cfg(not(unix))]
pub(crate) fn run(_name: &str) -> Result<(), Failure> {
    Err(String::from("xtask bench <scenario> runs on Unix only").into())
}

#[cfg(unix)]
pub(crate) fn run_public(args: &[String]) -> Result<(), Failure> {
    public::run(args)
}

#[cfg(not(unix))]
pub(crate) fn run_public(_args: &[String]) -> Result<(), Failure> {
    Err(String::from("xtask bench public runs on Unix only").into())
}
