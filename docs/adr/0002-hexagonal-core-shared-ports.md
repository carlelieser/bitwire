# ADR-0002: Hexagonal core; built-ins implement the same ports as plugins

- Status: Accepted

## Context

The MVP ships only HTTP(S). FTP/SFTP, BitTorrent, HLS/DASH, HTTP/3,
post-processing, and third-party plugins come later. SPEC §7 says the MVP must
prove Bitwire is "built on the adapter architecture" so the rest of the
roadmap is additive, and §7.2 says each later item is designed now so it lands
without core rework.

G5 asks that new protocols, resolvers, and post-processing steps arrive as
plugins without forking the core. FR-X1 requires every built-in protocol and
post-processor to be an adapter behind a core port.

A plugin contract is only trustworthy if the built-ins use it too. If a
built-in adapter could reach into the core through a private hook, plugins
would be second-class and the gap would show only when someone tried to
write one.

## Decision

- The domain core, `bw-core`, defines ports as Rust traits in
  `bw-core::ports` and depends on nothing else. It has no Tokio and no I/O.
- Layers: API (`bw-rpc`) → application (`bw-app`) → domain core (`bw-core`)
  ← adapters (`bw-adapter-*`, `bw-store-*`), on top of `bw-runtime`.
  Dependencies point down to `bw-core` only. The core never imports an
  adapter.
- `bw-engine` is the only library crate that depends on every adapter. It
  registers them with the `AdapterRegistry` at startup.
- Built-in adapters implement the same port traits that plugin adapters do.
  `bw-plugin-host` wraps each WASM export in a struct that implements the
  same trait. If a built-in needs a private hook, the port is wrong.
- Adapter selection is the same for both: a user pin wins, then the highest
  `handles()` answer (`Host` over `Scheme`), then user priority, and only then
  built-in over plugin.
- Retry policy lives in the core. `ProtocolError` carries a `Retry`
  classification instead of each adapter retrying on its own.
- `StoragePort`, `StatePort`, and `CredentialPort` are core infrastructure.
  They are adapters, but plugins cannot provide them.
- `cargo-deny` and `cargo xtask check-layers` enforce the dependency rule.
  Every adapter of a port must pass that port's contract suite in
  `bw-testkit`.

## Consequences

Positive:

- New protocols and steps are added as adapters. The roadmap stays additive.
- The plugin contract is honest. The scheduler, limiter, storage, and
  verifier treat plugin adapters the same as built-ins.
- The state machine is a pure function, `transition(state, event)`, so it is
  unit-testable without I/O. Fake adapters make the rest testable too.
- The port contract suites double as the plugin conformance suite
  (`bitwire-plugin test --conformance`).

Negative / costs:

- Ports are trait objects with `#[async_trait]`, so each call allocates a
  boxed future. The cost is negligible at chunk granularity (≥ 16 KiB).
- A port must be designed wide enough before the adapters that need it exist.
  A missing capability means changing the port, and for plugins that means a
  versioned WIT change.
- Not every protocol fits one port. BitTorrent needed `SwarmPort`
  (ADR-0004).
- The layer lint and the contract suites are code the project must maintain.

## Alternatives considered

The docs name no alternative architecture. The decision rules out:

- Domain code that imports protocol, storage, or OS code directly.
- Private hooks that let built-ins do what plugins cannot.
- Separate code paths for built-in and plugin adapters in the scheduler,
  limiter, storage, or verifier.

## References

- [ARCHITECTURE §1 Principles](../ARCHITECTURE.md#1-principles)
- [ARCHITECTURE §3 Layers](../ARCHITECTURE.md#3-layers)
- [ARCHITECTURE §5.1 Job state machine](../ARCHITECTURE.md#51-job-state-machine)
- [ARCHITECTURE §6 Ports](../ARCHITECTURE.md#6-ports)
- [ARCHITECTURE §6.6 Adapter registry](../ARCHITECTURE.md#66-adapter-registry)
- [ARCHITECTURE §14 Testing strategy](../ARCHITECTURE.md#14-testing-strategy)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §7 Minimum viable product](../SPEC.md#7-minimum-viable-product-v01)
- [SPEC §5.6 Extensibility](../SPEC.md#56-extensibility)
- [PLUGINS §1 Goals](../PLUGINS.md#1-goals)
