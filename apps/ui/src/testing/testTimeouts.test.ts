import { describe, expect, it } from "vitest";

import { LIMITS_LEFT_ALONE, LIMITS_RAISED } from "./testTimeouts.fixtures";
import { ALLOWED_OVERRIDES, checkOverrides, overrideLines } from "./testTimeouts";

const TESTS = import.meta.glob<string>("../**/*.test.{ts,tsx}", { query: "?raw", import: "default", eager: true });
const CONFIG = import.meta.glob<string>("../../vite.config.ts", { query: "?raw", import: "default", eager: true });

/** Files by path from `apps/ui`. */
const files = Object.fromEntries(Object.entries({ ...TESTS, ...CONFIG }).map(([path, text]) => [path.replace(/^(\.\.\/)+/, path.startsWith("../../") ? "" : "src/"), text]));

describe("the limits a test may raise", () => {
  it.each(Object.entries(LIMITS_RAISED))("finds a limit raised by %s", (_, text) => {
    expect(overrideLines(text).length).toBeGreaterThan(0);
  });

  it.each(Object.entries(LIMITS_LEFT_ALONE))("leaves alone %s", (_, text) => {
    expect(overrideLines(text)).toEqual([]);
  });

  it("names the line, and a file nobody allowed", () => {
    expect(overrideLines(LIMITS_RAISED.perTestNumber)).toEqual([3]);
    expect(checkOverrides({ "src/a.test.ts": LIMITS_RAISED.perTestNumber }, {})).toEqual(["src/a.test.ts:3 raises a time limit; make the test count its work instead"]);
  });

  it("lets a file raise a limit only with a reason, and only while it does", () => {
    const raised = { "src/a.test.ts": LIMITS_RAISED.option };

    expect(checkOverrides(raised, { "src/a.test.ts": "a real socket takes the time" })).toEqual([]);
    expect(checkOverrides(raised, { "src/a.test.ts": " " })).toEqual(["src/a.test.ts is allowed to raise a time limit without a reason"]);
    expect(checkOverrides({ "src/a.test.ts": LIMITS_LEFT_ALONE.plain }, { "src/a.test.ts": "no longer true" })).toEqual(["src/a.test.ts is allowed to raise a time limit but does not"]);
  });

  it("is met by every test file and the config in the UI", () => {
    expect(Object.keys(files)).toContain("vite.config.ts");
    expect(Object.keys(files)).toContain("src/add/probeQueue.test.ts");
    expect(checkOverrides(files, ALLOWED_OVERRIDES)).toEqual([]);
  });
});
