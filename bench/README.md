# Benchmarks

`cargo xtask bench` runs every `benches/*.rs` in the workspace. Each prints
`BENCH {"name", "value", "unit"}` lines through `bw_testkit::bench`; every
metric is lower-is-better.

- `cargo xtask bench` writes `target/bench/latest.json`.
- `cargo xtask bench --record <machine>` also writes
  `bench/baselines/<machine>.json`. Commit it when a change moves a
  metric on purpose.
- `cargo xtask bench --compare <machine>` fails when a metric is more than
  5% worse than that machine's baseline, or disappears.

Baselines are only comparable on the machine that recorded them. The NFR
targets in SPEC §6 are measured on the reference machine with the
`reference` baseline once the transfer engine exists; until then the
harness covers the state machine, the state store, and engine cold start.

## v0.1's performance criteria

`cargo xtask bench <scenario>` measures one of SPEC §6.1's v0.1 criteria on
this host and appends its rows to [`results/v0.1.md`](results/v0.1.md).
It runs on Unix only: it speaks the engine's RPC itself over the engine's
Unix socket (`api.hello`, `job.add`, and `job.get` each second), since
xtask depends on no workspace crate. `cargo xtask bench --help` lists the
scenarios.

| Scenario | Criteria       | Run                                                                                   |
| -------- | -------------- | ------------------------------------------------------------------------------------- |
| `p1`     | NFR-P1         | 10 GiB over TLS 1.3, 16 connections, 1 Gbit/s; throughput over the middle 60 s        |
| `p3`     | NFR-P3         | `p1`'s run with a SHA-256 checksum; engine CPU over the middle 60 s                   |
| `idle`   | NFR-P4, NFR-P5 | no jobs; 60 s to settle, then CPU over 60 s and peak RSS                               |
| `p9`     | NFR-P9         | `p1`'s run; bytes the whole engine process wrote over bytes the server sent           |

- It runs the release `target/release/bitwired` and `bw-bench-server`
  (bw-testkit), and does not build them: build them first, through the
  build queue, with `cargo build --release --locked -p bitwired -p
  bw-testkit --bins`, then run the scenario on an idle host.
- `bw-bench-server` serves seeded content, generated as it is sent, with
  ranges, over TLS 1.3 on loopback, behind one token-bucket link; `--h2`
  offers HTTP/2. When its stdin closes it prints the bytes it sent and the
  attempt times for each path.
- The engine gets a fresh data folder and default settings, plus
  `--set tls.insecure_hosts=["127.0.0.1"]`; each result row says so.
- The sampler reads the engine process: `proc_pid_rusage` (CPU, bytes
  written) and `proc_pidinfo(PROC_PIDTASKINFO)` (RSS) on macOS, `/proc` on
  Linux. NFR-P9's bytes written are the whole process's.
