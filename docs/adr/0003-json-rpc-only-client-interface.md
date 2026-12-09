# ADR-0003: JSON-RPC 2.0 over local IPC as the only client interface

- Status: Accepted

## Context

ADR-0001 puts all state in one engine and makes clients stateless views.
Those clients differ a lot:

- The desktop app is a Tauri shell with a webview.
- The CLI must cover every engine operation, with JSON output (FR-U2).
- The browser extension runs in an MV3 background context and reaches native
  code only through native messaging.
- Later, a web UI and remote clients connect over the network (FR-U4), and
  existing aria2 tools expect aria2's RPC (FR-U5).

FR-U3 requires a versioned local RPC API. The developer/ops persona needs a
scriptable engine. If each client had its own private channel, features would
drift between clients and the "documented local API" in SPEC §1.2 would not
exist.

## Decision

- The engine exposes one API: JSON-RPC 2.0. No client has another way in.
- Local transports are a Unix domain socket (`0600`, peer UID check) and a
  named pipe (owner-only DACL, client SID check). Both require the session
  token from `<data_dir>/rpc.token`, which rotates on engine start.
- Local IPC frames each message with a 4-byte big-endian length (max 16 MiB).
- The first call on every connection must be `api.hello`. It selects the API
  version and returns the connection's scope.
- Scopes are `capture`, `read`, `control`, and `admin`. Local clients get
  `admin`, except `bitwire-nmhost`, which gets `capture`.
- The browser extension talks to `bitwire-nmhost` over native messaging. The
  relay forwards to the engine over local RPC.
- Method schemas are generated from Rust types (`schemars`) into an OpenRPC
  file. The TypeScript client and the CLI's method-to-subcommand table are
  generated from it. CI fails if either is stale.
- Events are JSON-RPC notifications with coalesced deltas and bounded
  per-subscriber buffers.
- Remote mode (v0.4) carries the same protocol over WebSocket with TLS and
  scoped tokens. The aria2 shim maps aria2 methods onto this API.

## Consequences

Positive:

- One documented surface serves desktop, CLI, extension, and remote clients.
- Every method maps to a CLI subcommand, so the CLI cannot fall behind.
- Contract tests compare the schema, the server, and the generated client.
- Scopes limit what each client can do. A compromised extension holds only
  `capture`.

Negative / costs:

- Anything a client needs must exist as an RPC method or event first.
- The API is a compatibility commitment. API v1 is frozen at v1.0, and
  `api.hello` must negotiate versions with older and newer clients.
- The extension needs a separate relay binary, a native-messaging manifest
  per browser, and replies under the 1 MB native-messaging limit.
- A slow subscriber that overflows its 1,024-event buffer gets
  `events.resync` and must re-fetch with `job.list`.
- Local transports need per-OS access checks plus a token (NFR-S3).

## Alternatives considered

The docs name no rejected protocol. The decision rules out:

- Client-specific channels, such as a separate API for the extension.
- Clients reading the database or engine files directly.
- An HTTP listener by default. Network access exists only in opt-in remote
  mode with TLS, a token, and an `Origin`/`Host` allowlist.

## References

- [ARCHITECTURE §9 API layer](../ARCHITECTURE.md#9-api-layer)
- [ARCHITECTURE §9.1 Transport](../ARCHITECTURE.md#91-transport)
- [ARCHITECTURE §9.2 Protocol](../ARCHITECTURE.md#92-protocol)
- [ARCHITECTURE §9.4 Events](../ARCHITECTURE.md#94-events)
- [ARCHITECTURE §9.5 Remote mode and aria2 shim](../ARCHITECTURE.md#95-remote-mode-and-aria2-shim-v04)
- [ARCHITECTURE §10.3 Browser extension](../ARCHITECTURE.md#103-browser-extension)
- [ARCHITECTURE §12.3 Security](../ARCHITECTURE.md#123-security)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §5.5 Interfaces](../SPEC.md#55-interfaces)
- [FEATURES F-5.3 RPC API](../FEATURES.md#f-53-rpc-api--mvp--fr-u3)
