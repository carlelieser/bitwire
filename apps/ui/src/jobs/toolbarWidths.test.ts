import { describe, expect, it } from "vitest";

const STYLESHEETS = import.meta.glob<string>("./*.css", { query: "?raw", import: "default", eager: true });
const TITLE = STYLESHEETS["./listtitle.css"] ?? "";
const SEARCH = STYLESHEETS["./search.css"] ?? "";

/** The container width at or below which the rule hiding `hidden` applies. */
function hidesBelow(hidden: string): number {
  const escaped = hidden.replaceAll(".", "\\.");
  const rule = new RegExp(`@container \\(max-width: (\\d+)px\\) \\{[^@]*?${escaped}[^}]*\\{[^}]*display: none`).exec(TITLE);
  return Number(rule?.[1] ?? 0);
}

describe("the list toolbar in a narrow list (P-172)", () => {
  it("hides Filter's words first and Add's words after, at a narrower list", () => {
    const filter = hidesBelow(".filter-button .collapsible");
    const add = hidesBelow(".job-list-title > .bw-button .collapsible");

    expect(filter).toBeGreaterThan(0);
    expect(add).toBeGreaterThan(0);
    expect(filter).toBeGreaterThan(add);
  });

  it("keeps the active-filter count when Filter's words are hidden", () => {
    expect(TITLE).not.toMatch(/\.filter-count[^{]*\{[^}]*display: none/);
  });

  it("never collapses the search field below 120 px", () => {
    expect(SEARCH).toMatch(/\.search-field \{[^}]*min-width: 120px/);
  });
});
