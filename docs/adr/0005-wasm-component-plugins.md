# ADR-0005: WASM Component Model for plugins; no native plugins

- Status: Accepted

## Context

G5 requires new protocols, resolvers, and post-processing steps to arrive as
plugins without forking the core. FR-X2 requires third-party plugins with
declared, user-approved capabilities. Plugin code is untrusted:

- NFR-S4: plugins run in a sandbox with deny-by-default capabilities.
- NFR-R5: a crashing or hung plugin cannot crash, block, or corrupt the
  engine.

The engine runs on macOS, Windows, Linux, FreeBSD, and Android, on x64 and
arm64. Plugin authors want a stable ABI, a good SDK, and easy distribution.
The roadmap also lists plugin abuse (malware, piracy tools) as a high-impact
risk.

## Decision

- Plugins are WebAssembly components targeting WASI 0.2 and the versioned WIT
  package `bitwire:plugin`. Native plugins are not supported.
- A plugin is a `.bwx` package: a manifest, one WASM component, and optional
  icon and locale files.
- The host is Wasmtime with the Component Model. Each plugin instance has its
  own `Store`. Epoch interruption enforces wall-time limits, fuel caps CPU,
  and a `ResourceLimiter` caps memory.
- Plugins have no ambient authority. Network, files, credentials, exec, and
  engine access are host imports gated by capabilities that the manifest
  declares and the user grants.
- The host wraps plugin exports as port adapters (ADR-0002).
- A trap, timeout, or limit breach fails only the current call with
  `PluginError::Fault`. Repeated faults disable the plugin.
- Cranelift compiles plugins where runtime code generation is allowed;
  Wasmtime's Pulley interpreter runs them elsewhere.
- Plugin UI is declarative (ui-schema). Plugins never inject HTML or JS.

## Consequences

Positive:

- Sandboxing: a plugin can do only what its granted capabilities allow, and
  a fault never takes down the engine.
- One portable package runs on every platform the engine runs on.
- Plugins are language-neutral. SDKs cover Rust, TypeScript, and Go.
- Capabilities are reviewable at install, in the registry, and on update.
  An update that adds capabilities needs re-approval.

Negative / costs:

- WASM component tooling is still moving (WASI 0.2 → 0.3). The roadmap
  mitigates this by pinning Wasmtime per release, supporting two WIT majors,
  and adapter shims.
- WASI 0.2 plugins see blocking calls. The host runs each call on a Wasmtime
  fiber; native async waits for WASI 0.3.
- WIT records are not extensible. New fields need a major version, so records
  that will grow end with an `extra` map.
- Plugins on Pulley run slower when CPU-bound.
- Some capabilities do not exist on every platform. `exec` and `files.fs`
  return `unsupported` on Android.
- The host must implement and maintain a capability broker, instance pools,
  limits, and a fault-injection suite.

## Addendum: plugin calls and the engine's threads (2026-12)

Wasmtime 51 runs an async call's guest on a fiber that is polled on
whichever thread polls the call's future, and keeps no threads of its
own; its documentation names epoch interruption with an async yield as
the most efficient way to keep a guest from holding that thread. A
plugin call could either share the engine's async runtime and yield at
epoch ticks, or run on a runtime or thread pool of the plugin host's own.

Decision: plugin calls share the engine's runtime and yield at every
epoch tick. The epoch ticks every 10 ms from a thread of its own while a
call is in flight, started with the first and stopped and joined with
the last, so no thread exists while no plugin call runs. Once the plugin
host drops, a new call is refused, and the thread ticks on only until
the last call already in flight ends, at most that call's timeout, so
no call in flight is left without ticks. The thread only moves
the epoch; whether a call has timed out is decided on the injected clock.
It sits behind a small port (`EpochTicker`), and tests tick by hand
instead of running the thread. Tokio fires a timer only when a worker gets back to it,
so a tick source on the runtime would stop while guests held every
worker. Each yield looks at the call's timeout before the guest runs
again. A call therefore holds a worker for at most one tick and one
instruction, and ends after its timeout within one tick plus the
runtime's timer latency; Wasmtime checks the epoch only at function entries and loop
headers, and the longest instruction, a `memory.fill` or `memory.copy`
of the whole memory, took 22 ms at the 256 MiB host maximum (PLUGINS §5).

A pool of the plugin host's own would cost a second runtime's threads
and a hop between runtimes for every host import (the store, the log,
the network environment all live on the engine's runtime), and would
still need the epoch yield to end a call at its timeout; it would keep
plugins off the engine's workers but not off its cores. The shared
runtime with a yield per tick bounds both well enough.

## Alternatives considered

- **Native (dylib) plugins.** Rejected for safety and portability. They
  cannot meet the "safe by construction" goal (deny-by-default capabilities,
  no engine crash) or the "portable" goal (one `.bwx` package for every
  platform) in PLUGINS §1.
- **Plugins that render HTML/JS into the desktop app.** Rejected: UI
  contributions are declarative only and rendered natively by each client.

## References

- [ARCHITECTURE §11 Plugin host](../ARCHITECTURE.md#11-plugin-host)
- [ARCHITECTURE §12.3 Security](../ARCHITECTURE.md#123-security)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §6.2 Reliability](../SPEC.md#62-reliability)
- [SPEC §6.3 Security and privacy](../SPEC.md#63-security-and-privacy)
- [SPEC §9 Constraints](../SPEC.md#9-constraints)
- [PLUGINS §1 Goals](../PLUGINS.md#1-goals)
- [PLUGINS non-goals](../PLUGINS.md#non-goals)
- [PLUGINS §4 Capabilities](../PLUGINS.md#4-capabilities)
- [PLUGINS §5 Host integration](../PLUGINS.md#5-host-integration)
- [PLUGINS §10 Versioning and compatibility](../PLUGINS.md#10-versioning-and-compatibility)
- [PLUGINS §12 Platform support](../PLUGINS.md#12-platform-support)
- [ROADMAP risks](../ROADMAP.md#risks)
