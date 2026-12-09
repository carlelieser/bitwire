# ADR-0008: Web UI is the desktop front end with a WebSocket transport

- Status: Accepted

## Context

FR-U4 requires remote engine access over TLS with token auth, and a web UI
served by the engine. It ships in v0.4. The homelab persona runs the engine on
a NAS and controls it from a laptop or phone.

The desktop app already has a full front end in `apps/ui`: TypeScript and
SolidJS, the component layer (ADR-0012), Fluent strings, and the screens
specified in FEATURES F-5.1. A second web front end would duplicate all of
it. SPEC §10 records the question as D2, "Web UI codebase".

## Decision

- The web UI is the desktop front end built for the browser. Only the
  transport differs.
- The front end reaches the engine through an `EngineTransport` interface
  with two implementations:
  - Tauri commands, for desktop and mobile shells.
  - WebSocket, for the web UI.
- No other code differs between the builds.
- In remote mode the engine's HTTPS listener serves the web UI at `/` and the
  WebSocket API at `/rpc`.
- The web UI signs in at `POST /session` with a token. The engine answers
  with an `HttpOnly`, `Secure`, `SameSite=Strict` cookie bound to that token.
  Revoking the token ends its sessions.
- Features that need the shell are absent on the web: the welcome flow, tray,
  Dock, launch at login, Restart engine, Open, and Reveal. Folder fields fall
  back to text with server-side autocomplete through `fs.listDirs`.
- The token's scope drives the UI: a `read` token hides mutating controls.

## Consequences

Positive:

- One UI to build, test, and translate.
- Feature parity by construction: a screen added to the desktop app exists in
  the web UI.
- The desktop E2E suite runs against the web build. The v0.4 exit criterion is
  that the web UI passes the desktop front-end E2E suite over the WebSocket
  transport.

Negative / costs:

- The front end must handle missing shell features and per-scope read-only
  states on every screen that touches them.
- It must run both in a Tauri webview and in ordinary browsers.
- Serving a UI to browsers adds browser threats: requests must carry an
  allowlisted `Origin` and `Host`, and sign-in uses a cookie bound to the
  token.

## Alternatives considered

- **A separate web UI codebase.** Rejected: it would be a second UI to build,
  test, and translate, and parity would depend on discipline instead of
  construction.

## References

- [ARCHITECTURE §9.5 Remote mode and aria2 shim](../ARCHITECTURE.md#95-remote-mode-and-aria2-shim-v04)
- [ARCHITECTURE §10.1 Desktop (Tauri 2)](../ARCHITECTURE.md#101-desktop-tauri-2)
- [ARCHITECTURE §14 Testing strategy](../ARCHITECTURE.md#14-testing-strategy)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §5.5 Interfaces](../SPEC.md#55-interfaces)
- [SPEC §10 Decisions (D2)](../SPEC.md#10-decisions)
- [FEATURES F-5.4 Remote engine and web UI](../FEATURES.md#f-54-remote-engine-and-web-ui--v04--fr-u4)
- [ROADMAP v0.4](../ROADMAP.md#v04--remote-engine-and-http3)
