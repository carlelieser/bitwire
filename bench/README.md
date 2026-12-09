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
