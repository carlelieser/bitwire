# ADR-0011: UI components from `shadcn-solid`; TanStack Virtual for long lists

- Status: Superseded by [ADR-0012](0012-own-component-layer-on-kobalte.md)

## Context

The shared front end in `apps/ui` is SolidJS. It serves the desktop app, the
web UI (ADR-0008), and the mobile shells (ADR-0010), so one set of components
must work in all of them.

The components had to meet these requirements:

- NFR-C3: the desktop UI meets WCAG 2.2 AA, with full keyboard operation and
  screen-reader labels on all controls.
- Light, dark, and system themes, and compact and comfortable densities
  (FEATURES F-5.1).
- NFR-P7: a 10,000-job list must scroll while 100 jobs report progress, with
  p99 frames ≤ 16.7 ms and none over 50 ms.

## Decision

As recorded:

- UI components come from `shadcn-solid`.
- Components are copied into the repository, so they stay Bitwire's to fix.
- Themes and densities are carried by CSS-variable tokens across desktop,
  web, and mobile.
- TanStack Virtual renders long lists.

## Consequences

Expected when accepted:

- Positive: accessible Solid components toward WCAG 2.2 AA (NFR-C3).
- Positive: copied components stay Bitwire's to fix.
- Positive: CSS-variable tokens would carry themes and densities to every
  client.

What led to the supersession:

- `shadcn-solid` and other Solid ports of shadcn are outdated and
  unmaintained. ADR-0012 replaces them with a maintained, unstyled primitive
  library under Bitwire's own component layer.

The parts that survived into ADR-0012: CSS custom-property tokens for themes
and densities, and TanStack Virtual for long lists.

## Alternatives considered

The docs record no alternatives for this decision. ADR-0012 records the
replacement.

## References

- [ADR-0012](0012-own-component-layer-on-kobalte.md)
- [ARCHITECTURE §16 Architecture decision records](../ARCHITECTURE.md#16-architecture-decision-records)
- [SPEC §6.1 Performance](../SPEC.md#61-performance)
- [SPEC §6.4 Portability and accessibility](../SPEC.md#64-portability-and-accessibility)
- [FEATURES F-5.1 Desktop app](../FEATURES.md#f-51-desktop-app--mvp--fr-u1)
