# Architecture decision records

An Architecture Decision Record (ADR) captures one decision that shapes how
Bitwire is built: the problem, what was decided, what it costs, and what it
rules out. [ARCHITECTURE §16](../ARCHITECTURE.md#16-architecture-decision-records)
lists every ADR with a one-line rationale; the files here are the long-form
records behind that table. New code that does not fit the structure in
ARCHITECTURE.md needs an ADR first. A decision that is replaced is not edited
away: its status becomes "Superseded by ADR-NNNN" and the new record says
which one it supersedes.

## Template

Each record is `NNNN-short-kebab-title.md` and contains:

```markdown
# ADR-NNNN: <Title>

- Status: Accepted | Superseded by ADR-NNNN

## Context

## Decision

## Consequences

Positive:

Negative / costs:

## Alternatives considered

## References
```

## Index

| ADR  | Title | Status |
| ---- | ----- | ------ |
| 0001 | [Rust engine, Tauri desktop app, one engine per user](0001-rust-engine-tauri-desktop-single-engine.md) | Accepted |
| 0002 | [Hexagonal core; built-ins implement the same ports as plugins](0002-hexagonal-core-shared-ports.md) | Accepted |
| 0003 | [JSON-RPC 2.0 over local IPC as the only client interface](0003-json-rpc-only-client-interface.md) | Accepted |
| 0004 | [Swarm protocols implement `ProtocolPort` + `SwarmPort`](0004-swarm-protocols-swarmport.md) | Accepted |
| 0005 | [WASM Component Model for plugins; no native plugins](0005-wasm-component-plugins.md) | Accepted |
| 0006 | [SQLite + Roaring bitmaps for segment state](0006-sqlite-roaring-segment-state.md) | Accepted |
| 0007 | [BitTorrent on `libtorrent-rasterbar` 2.0 via `cxx`](0007-bittorrent-libtorrent-rasterbar.md) | Accepted |
| 0008 | [Web UI is the desktop front end with a WebSocket transport](0008-web-ui-shares-desktop-front-end.md) | Accepted |
| 0009 | [Plugin registry is a Git-reviewed, signed static index on a CDN](0009-static-signed-plugin-registry.md) | Accepted |
| 0010 | [Mobile clients are Tauri 2 mobile shells over the shared front end](0010-mobile-tauri-shells.md) | Accepted |
| 0011 | [UI components from `shadcn-solid`; TanStack Virtual for long lists](0011-shadcn-solid-components.md) | Superseded by [ADR-0012](0012-own-component-layer-on-kobalte.md) |
| 0012 | [UI components are Bitwire's own layer on Kobalte primitives; TanStack Virtual for long lists](0012-own-component-layer-on-kobalte.md) | Accepted |
| 0013 | [The job list is a view the engine holds](0013-engine-held-list-views.md) | Accepted |
| 0014 | [End-to-end QA drives the real app in VMs](0014-end-to-end-qa-in-vms.md) | Accepted |
