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

Baselines are only comparable on the machine that recorded them. These
benches cover the state machine, the state store, and engine cold start.
SPEC §6.1's v0.1 criteria (NFR-P1, P3, P4, P5, P9) are measured by the
scenarios below, on the host that runs them, and recorded in
[`results/v0.1.md`](results/v0.1.md), not by a baseline.

## v0.1's performance criteria

`cargo xtask bench <scenario>` measures one of SPEC §6.1's v0.1 criteria on
this host and appends its rows to [`results/v0.1.md`](results/v0.1.md).
It runs on Unix only: it speaks the engine's RPC itself over the engine's
Unix socket (`api.hello`, `job.add`, and `job.get` each second), since
xtask depends on no workspace crate. `cargo xtask bench --help` lists the
scenarios.

| Scenario | Criteria       | Run                                                                                                                                              |
| -------- | -------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ |
| `p1`     | NFR-P1         | 10 GiB over TLS 1.3, 16 connections, 1 Gbit/s; throughput over the middle 60 s                                                                    |
| `p3`     | NFR-P3         | `p1`'s run with a SHA-256 checksum; engine CPU over the middle 60 s, met only if that window also holds P1's rate (else "not met: not at rate") |
| `idle`   | NFR-P4, NFR-P5 | no jobs; 60 s to settle, then CPU over 60 s and peak RSS                                                                                          |
| `p9`     | NFR-P9         | `p1`'s run; bytes the whole engine process wrote over bytes the server sent; not met if it wrote less than was sent                              |

- **Build first, in two invocations.** The scenarios run the release
  `bitwired` and `bw-bench-server` (bw-testkit) from the release folder of
  `CARGO_TARGET_DIR`, or of `target`, and do not build them. Build each on
  its own, through the build queue: `cargo build --release --locked -p
  bitwired`, then `cargo build --release --locked -p bw-testkit --bins`.
  One invocation naming both unifies their features and builds an engine
  that is not the one that ships. Run the scenario on an idle host.
- A binary older than the newest commit that changed source (`crates/`,
  `bins/`, the root manifest and lock) is named in the rows it measures
  (`STALE BINARY`) and on stderr. Each row carries `git describe --always
  --dirty` and the engine's own version from its hello.
- `bw-bench-server` serves seeded content, generated as it is sent, with
  ranges, over TLS 1.3 on loopback, behind one token-bucket link; `--h2`
  offers HTTP/2. When its stdin closes it prints the bytes it sent, the
  attempt times for each path, and the most connections it had open; the
  row carries that peak.
- **The link shapes body bytes.** 1 Gbit/s of body is easier than SPEC's
  1 Gbit/s Ethernet, where a TLS payload tops out near 941 Mbit/s (headers
  and framing take the rest). P1's 950 Mbit/s is therefore measured against
  body bytes the link releases, not wire bytes.
- The engine gets a fresh data folder and default settings, plus
  `--set tls.insecure_hosts=127.0.0.1`; each result row says so.
- Each run owns a new folder under the temporary folder (`TMPDIR`, mode
  0700, refused if it exists), removed when the run ends however it ends.
  The row names the folder's filesystem. `p9` refuses Linux `tmpfs`, which
  writes nothing to storage.
- The sampler reads the engine process: `proc_pid_rusage` (CPU, bytes
  written) and `proc_pidinfo(PROC_PIDTASKINFO)` (RSS) on macOS, `/proc` on
  Linux, where bytes written are `write_bytes` less `cancelled_write_bytes`.
  NFR-P9's bytes written are the whole process's.
- Every wait has a limit: the engine's start (30 s), each RPC call (30 s),
  and a transfer (10 min).

## Public benchmark (SPEC §8, P-81)

`cargo xtask bench public [<hosts-file>] [--rounds <n>] [--target <ratio>]
[--allow-few]` downloads the same file from each host in the host list
(default `bench/public-hosts.txt`, one https URL per line) with both
Bitwire and Chrome, alternating the order between them over 3 rounds
by default. The list is owned by the Product owner and must contain
20 hosts serving files of 100 MB to 5 GB. Each attempt's file is
deleted when the attempt ends.

Chrome is driven through Playwright: the `chrome` channel when Google
Chrome is installed, otherwise Playwright's bundled Chromium, and the
result states which one was used. This needs a release build of
`bitwired`, `node` with the `playwright` package, and `curl`. A host
whose size is outside the allowed range, or where either browser fails
more than one attempt, is excluded and the reason is printed; a run
with fewer than 18 valid hosts fails. The tool reports the median of
the per-host Chrome/Bitwire time ratios and fails when that median is
below the target (2.0 by default) or any per-host ratio is below
0.95. Use `--allow-few` to measure a smaller list.
