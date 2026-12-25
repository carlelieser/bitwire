import { describe, expect, it } from "vitest";

const STYLESHEETS = import.meta.glob<string>("./*.css", { query: "?raw", import: "default", eager: true });
const CSS = STYLESHEETS["./connections.css"] ?? "";

/** The container width at or below which a rule hides `column`. */
function hidesBelow(column: string): number {
  const rule = new RegExp(`@container \\(max-width: (\\d+)px\\) \\{[^@]*?\\.${column}[^}]*\\{[^}]*display: none`).exec(CSS);
  return Number(rule?.[1] ?? 0);
}

describe("the Connections table's width rules (P-172)", () => {
  it("drops Retries first and the byte range at a narrower pane", () => {
    const retries = hidesBelow("col-retries");
    const range = hidesBelow("col-range");

    expect(range).toBeGreaterThan(0);
    expect(retries).toBeGreaterThan(range);
  });

  it("never hides the host, speed or status", () => {
    expect(CSS).not.toMatch(/\.col-(host|speed|status)[^{]*\{[^}]*display: none/);
  });

  it("takes the width it has, with no sideways scroll", () => {
    expect(CSS).toMatch(/\.connections-table \{[^}]*table-layout: fixed/);
    expect(CSS).not.toMatch(/overflow-x: (auto|scroll)/);
  });
});
