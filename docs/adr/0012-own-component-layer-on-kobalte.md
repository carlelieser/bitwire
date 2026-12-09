# ADR-0012: UI components are Bitwire's own layer on Kobalte primitives; TanStack Virtual for long lists

- Status: Accepted
- Supersedes: [ADR-0011](0011-shadcn-solid-components.md)

## Context

ADR-0011 took UI components from `shadcn-solid`. `shadcn-solid` and the other
Solid ports of shadcn are outdated and unmaintained, so they cannot be the
base for the shared front end.

The requirements from ADR-0011 still hold:

- NFR-C3: WCAG 2.2 AA, full keyboard operation, and screen-reader labels on
  all controls, checked by axe on every commit and a manual VoiceOver, NVDA,
  and Orca audit at v1.0.
- Light, dark, and system themes, and compact and comfortable densities.
- NFR-P7: a 10,000-job list scrolls while 100 jobs report progress, with p99
  frames ≤ 16.7 ms and none over 50 ms.

DESIGN.md is the visual source of truth for every client on the shared front
end: desktop, web UI, mobile, and the browser extension. It defines tokens
for color, type, spacing, radius, shadow, and size, and states that no
component hard-codes a value.

## Decision

- Bitwire has its own component layer in `apps/ui`, built on Kobalte's
  unstyled, accessible primitives.
- Kobalte supplies behavior and WAI-ARIA accessibility. DESIGN.md supplies
  the appearance.
- The component layer generates CSS custom properties from the DESIGN.md
  tokens. No component hard-codes a color, size, or duration.
- Screens import only this layer, never Kobalte directly.
- TanStack Virtual renders the job list and other long lists.
- The browser extension's UI is built with the same component layer and
  tokens.

## Consequences

Positive:

- Kobalte is actively maintained and provides WAI-ARIA behavior for
  WCAG 2.2 AA (NFR-C3).
- Kobalte is unstyled, so the look is fully Bitwire's and follows DESIGN.md.
- Wrapping Kobalte keeps screens independent of the library. Replacing it
  later would touch the component layer, not the screens.
- One token source drives themes and densities on every client.

Negative / costs:

- Bitwire owns the styling and the public API of every component. DESIGN.md
  §4 already specifies some of them (Button, JobRow, Feedback, SegmentMap).
- The wrapper layer is extra code to write and test.
- Kobalte supplies behavior, but accessibility of the composed screens is
  still verified by Bitwire's own axe checks and manual audit.

## Alternatives considered

- **`shadcn-solid` (ADR-0011) and other Solid ports of shadcn.** Rejected:
  outdated and unmaintained.
- **Screens using Kobalte directly.** Rejected: wrapping Kobalte in Bitwire's
  own layer keeps screens independent of the library.

## References

- [ADR-0011](0011-shadcn-solid-components.md)
- [ARCHITECTURE §10.1 Desktop (Tauri 2)](../ARCHITECTURE.md#101-desktop-tauri-2)
- [ARCHITECTURE §13 Key dependencies](../ARCHITECTURE.md#13-key-dependencies)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §6.1 Performance](../SPEC.md#61-performance)
- [SPEC §6.4 Portability and accessibility](../SPEC.md#64-portability-and-accessibility)
- [SPEC §10 Decisions (D5)](../SPEC.md#10-decisions)
- [DESIGN §1 Overview](../DESIGN.md#1-overview)
- [DESIGN §3 Tokens](../DESIGN.md#3-tokens)
- [DESIGN §4 Component guidelines](../DESIGN.md#4-component-guidelines)
- [FEATURES F-1.4 Extension UI](../FEATURES.md#extension-ui)
