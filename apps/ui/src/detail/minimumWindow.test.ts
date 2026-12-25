import { describe, expect, it } from "vitest";

import tauriConfig from "../../../desktop/tauri.conf.json?raw";
import { shared } from "../design/tokens";

const STYLESHEETS = import.meta.glob<string>("../**/*.css", { query: "?raw", import: "default", eager: true });
const LIST_MINIMUM = 300;
const HAIRLINE = 1;

function blockOf(selector: string): string {
  const css = STYLESHEETS["./detail.css"] ?? "";
  return new RegExp(`\\n${selector.replace(".", "\\.")} \\{([^}]*)\\}`).exec(css)?.[1] ?? "";
}

function minWidthOf(selector: string): number {
  return Number(/min-width: (\d+)px/.exec(blockOf(selector))?.[1] ?? 0);
}

function windowMinimum(): number {
  const config = JSON.parse(tauriConfig) as { app: { windows: { minWidth: number }[] } };
  return config.app.windows[0]?.minWidth ?? 0;
}

/** What the window must hold with the pane drawn at no width at all: the sidebar, the list's minimum and the hairlines (P-169). */
function floorWithoutPane(): number {
  const sidebar = Number.parseInt(shared["sidebar-width"] ?? "0", 10);
  return sidebar + minWidthOf(".jobs-column") + HAIRLINE;
}

describe("the smallest window with the detail pane open (#715, P-169)", () => {
  it("keeps the list at its 300 px minimum, which the rows need (P-167)", () => {
    expect(minWidthOf(".jobs-column")).toBe(LIST_MINIMUM);
  });

  it("lets the pane go below 300 px, so it takes what the window leaves and never runs past the edge", () => {
    const pane = blockOf(".detail-pane");

    expect(pane).toContain("flex: 0 1 auto");
    expect(minWidthOf(".detail-pane")).toBe(0);
    expect(pane).toMatch(/min-width: 0;/);
    expect(floorWithoutPane()).toBeLessThan(windowMinimum());
  });

  it("wraps the five tabs when the pane is too narrow for them, so none sits past the edge", () => {
    expect(STYLESHEETS["./detail.css"]).toMatch(/\.detail-pane \.bw-tab-list \{[^}]*flex-wrap: wrap/);
  });

  it("leaves about 278 px for the pane at the 800 px window", () => {
    expect(windowMinimum() - floorWithoutPane() - HAIRLINE).toBe(278);
  });
});
