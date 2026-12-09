# ADR-0001: Rust engine, Tauri desktop app, one engine per user

- Status: Accepted

## Context

Bitwire controls downloads from several clients: the desktop app, the CLI,
the browser extension, and later a web UI and mobile shells. All of them act
on the same jobs, queues, and settings.

The goals set hard demands on the process that does the work:

- G1: saturate links up to 10 Gbit/s on commodity hardware.
- G2: resume after crash, sleep, network change, or reboot without
  re-fetching checkpointed bytes.
- G6: idle near zero CPU and under 40 MB RSS.

If each client held its own state, two clients could disagree about a job or
write the same file. SPEC §9 already constrains the core language to Rust and
the UI to Tauri 2 with a TypeScript front end, and states that the engine is
the single writer of state.

## Decision

- The engine, `bitwired`, is written in Rust. It owns all state and performs
  all I/O.
- It runs as a per-user background process and holds an exclusive lock on
  `<data_dir>/engine.lock`, so there is exactly one engine per data
  directory.
- Clients are stateless views over the RPC API (ADR-0003). They never touch
  the database.
- The desktop app is a Tauri 2 shell (Rust) with a TypeScript + SolidJS
  front end. The shell connects to the engine with `bw-rpc-client`.
- On desktop installs, the app starts the engine on demand and the CLI starts
  it if absent, unless `--no-spawn` is given. The engine exits after
  `engine.idle_exit` when no client, active job, scheduled job, or seeding
  job remains.
- Headless installs run the engine as a systemd unit or a Docker image, with
  `engine.idle_exit = never`.
- The composition root `bw-engine` is a library. `bitwired`, the CLI's
  `--standalone` mode (with a temporary data directory), and the mobile
  shells embed it.

## Consequences

Positive:

- Rust gives memory safety and performance in the one process that does all
  network and disk I/O.
- One owner of state serves every client. Desktop, CLI, extension, and remote
  clients see the same jobs without any synchronization between them.
- Crash safety (NFR-R1) is a property of one process and its checkpointer,
  not of every client.
- Tauri gives small binaries and a native webview (ARCHITECTURE §13).

Negative / costs:

- There is an extra process to start, find, and restart. The desktop app
  needs a full engine-connection flow: start banners, a "Start failed"
  screen, and a **Restart engine** action (FEATURES F-5.1).
- Clients and engine can be different versions. `api.hello` negotiation must
  keep older clients working.
- Every client depends on the engine being reachable. The browser extension
  leaves downloads to the browser when it is not.
- Tauri uses the OS webview. On Linux the desktop app requires WebKitGTK 4.1
  (NFR-C1).
- The CLI's `--standalone` mode is a second engine instance, bounded by
  using its own temporary data directory.

## Alternatives considered

The docs record no rejected language or shell. The decision rules out:

- An engine, or engine state, inside each client.
- Clients reading or writing the database directly.
- More than one engine per data directory.

## References

- [ARCHITECTURE §1 Principles](../ARCHITECTURE.md#1-principles)
- [ARCHITECTURE §2 System context](../ARCHITECTURE.md#2-system-context)
- [ARCHITECTURE §10.1 Desktop (Tauri 2)](../ARCHITECTURE.md#101-desktop-tauri-2)
- [ARCHITECTURE §13 Key dependencies](../ARCHITECTURE.md#13-key-dependencies)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §2.1 Goals](../SPEC.md#21-goals)
- [SPEC §6.4 Portability and accessibility](../SPEC.md#64-portability-and-accessibility)
- [SPEC §9 Constraints](../SPEC.md#9-constraints)
- [FEATURES F-5.1 Engine connection](../FEATURES.md#engine-connection)
