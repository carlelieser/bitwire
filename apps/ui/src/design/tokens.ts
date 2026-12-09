// Design tokens from docs/DESIGN.md §3. The only place raw values live:
// components read them as CSS custom properties (`var(--surface-1)`).

export type Theme = "light" | "dark";

/** A literal value, or `{ alias }` naming another token. */
export type TokenValue = string | { alias: string };

/** Colors and shadows differ per theme. */
export const themed: Record<string, Record<Theme, TokenValue>> = {
  "surface-0": { light: "#f4f5f4", dark: "#0e1112" },
  "surface-1": { light: "#ffffff", dark: "#151a1b" },
  "surface-2": { light: "#ebedeb", dark: "#1b2123" },
  "surface-selected": { light: "#dcecf1", dark: "#123843" },
  border: { light: "#dadfdc", dark: "#283033" },
  "border-control": { light: "#7a827d", dark: "#66717a" },
  ink: { light: "#141817", dark: "#e7ecea" },
  "ink-muted": { light: "#575f5b", dark: "#9aa4a1" },
  "ink-disabled": { light: "#9aa19d", dark: "#58625f" },
  accent: { light: "#0a6782", dark: "#5cc6e0" },
  "accent-hover": { light: "#08566d", dark: "#84d6ea" },
  "on-accent": { light: "#ffffff", dark: "#06262e" },
  "accent-subtle": { light: "#dcecf1", dark: "#123843" },
  "accent-ink": { light: "#0a5f78", dark: "#7fd3e8" },
  danger: { light: "#b3261e", dark: "#ff8a7a" },
  "on-danger": { light: "#ffffff", dark: "#3a0b06" },
  "danger-subtle": { light: "#fbe9e7", dark: "#3a1713" },
  warning: { light: "#8a5300", dark: "#f2b04a" },
  "warning-subtle": { light: "#fcefd6", dark: "#33250c" },
  "focus-ring": { light: { alias: "accent" }, dark: { alias: "accent" } },
  "progress-track": { light: { alias: "accent-subtle" }, dark: { alias: "accent-subtle" } },
  "segment-done": { light: { alias: "accent" }, dark: { alias: "accent" } },
  "segment-active": { light: "#0a678266", dark: "#5cc6e066" },
  "segment-missing": { light: { alias: "surface-2" }, dark: { alias: "surface-2" } },
  "segment-failed": { light: { alias: "danger" }, dark: { alias: "danger" } },
  scrim: { light: "#14181766", dark: "#000000a6" },
  "shadow-popover": {
    light: "0 4px 16px rgba(20,24,23,0.12), 0 0 0 1px rgba(20,24,23,0.08)",
    dark: "0 4px 16px rgba(0,0,0,0.5), 0 0 0 1px rgba(255,255,255,0.08)",
  },
  "shadow-dialog": {
    light: "0 16px 48px rgba(20,24,23,0.20), 0 0 0 1px rgba(20,24,23,0.08)",
    dark: "0 16px 48px rgba(0,0,0,0.6), 0 0 0 1px rgba(255,255,255,0.08)",
  },
};

/** Type, spacing, radius, and size are the same in both themes. */
export const shared: Record<string, string> = {
  sans: '"IBM Plex Sans", system-ui, sans-serif',
  mono: '"IBM Plex Mono", ui-monospace, monospace',
  "space-1": "4px",
  "space-2": "8px",
  "space-3": "12px",
  "space-4": "16px",
  "space-5": "24px",
  "space-6": "32px",
  "radius-sm": "4px",
  "radius-md": "6px",
  "radius-lg": "10px",
  "radius-full": "9999px",
  "row-comfortable": "36px",
  "row-compact": "28px",
  "control-height": "28px",
  icon: "16px",
  "sidebar-width": "220px",
  "detail-pane-width": "360px",
  "status-bar-height": "24px",
  "motion-hover": "120ms ease-out",
  "motion-popover": "150ms ease-out",
  "motion-dialog": "200ms ease-out",
  "motion-progress": "250ms linear",
};

/** Type styles (DESIGN §3.2): family, size, line height, weight, tracking. */
export const typeStyles: Record<string, { family: "sans" | "mono"; size: string; line: string; weight: number; tracking?: string }> = {
  display: { family: "sans", size: "28px", line: "34px", weight: 600, tracking: "-0.01em" },
  title: { family: "sans", size: "18px", line: "24px", weight: 600 },
  heading: { family: "sans", size: "14px", line: "20px", weight: 600 },
  body: { family: "sans", size: "13px", line: "20px", weight: 400 },
  label: { family: "sans", size: "13px", line: "20px", weight: 500 },
  caption: { family: "sans", size: "12px", line: "16px", weight: 400 },
  mono: { family: "mono", size: "12px", line: "18px", weight: 400 },
};
