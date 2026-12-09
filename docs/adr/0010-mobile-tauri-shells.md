# ADR-0010: Mobile clients are Tauri 2 mobile shells over the shared front end

- Status: Accepted

## Context

FR-U6 requires an Android client with a local engine and an iOS
remote-control client. Both come after 1.0. The homelab persona controls a
NAS engine from a phone.

The desktop and web UI already share one front end in `apps/ui` (ADR-0008),
and the visual rules in DESIGN.md cover mobile too. The architecture records
that a four-person team cannot maintain a second native UI. SPEC §10 records
the question as D4, "Mobile UI".

The two platforms differ. Android can run the engine on the device. iOS
background limits rule out a local engine, so iOS is remote control only.

## Decision

- Android and iOS clients are Tauri 2 mobile shells over the shared front
  end. They reach the engine through the Tauri-commands implementation of
  `EngineTransport`.
- **Android** links the engine in-process: the shell embeds `bw-engine`.
  Transfers run as user-initiated data transfer jobs on Android 14 and later,
  or as a `dataSync` foreground service on older releases. Remote mode is
  included.
- **iOS** runs in remote-control mode against a desktop or NAS engine, and
  offers a share-sheet "Send to Bitwire".
- Plugins run on Android with Cranelift. Desktop-only capabilities (`exec`,
  `files.fs`) return `unsupported`. iOS has no engine, so it runs no plugins.

## Consequences

Positive:

- No second native UI to build and maintain.
- Mobile gets the same screens, strings, tokens, and components as desktop
  and web.
- The engine code is the same on Android as everywhere else; only the
  embedding differs.

Negative / costs:

- The mobile UI is bound to what the shared webview front end can do.
- Android background rules shape how transfers run; the acceptance test is
  that a download survives the app being backgrounded for 30 min.
- iOS cannot download locally; it needs a paired engine elsewhere.
- Plugins that need `exec` or `files.fs` cannot run on Android. Install is
  refused when such a capability is required, and the registry hides those
  plugins.
- Plugin authors need to test the Android case (`bitwire plugin dev
  --platform android`).

## Alternatives considered

- **A second, native mobile UI.** Rejected: a four-person team cannot
  maintain a second native UI.

## References

- [ARCHITECTURE §2 System context](../ARCHITECTURE.md#2-system-context)
- [ARCHITECTURE §3 Layers](../ARCHITECTURE.md#3-layers)
- [ARCHITECTURE §10.1 Desktop (Tauri 2)](../ARCHITECTURE.md#101-desktop-tauri-2)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §5.5 Interfaces](../SPEC.md#55-interfaces)
- [SPEC §10 Decisions (D4)](../SPEC.md#10-decisions)
- [FEATURES F-5.6 Mobile](../FEATURES.md#f-56-mobile--later--fr-u6)
- [PLUGINS §12 Platform support](../PLUGINS.md#12-platform-support)
- [DESIGN.md](../DESIGN.md)
- [ROADMAP Post-1.0](../ROADMAP.md#post-10)
