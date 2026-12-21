import { describe, expect, it } from "vitest";

import { parseQuery, previewHref, seedStorage } from "./query";

describe("parseQuery", () => {
  it("defaults to the full scenario in light theme with no window", () => {
    expect(parseQuery("")).toEqual({ window: undefined, scenario: "all", theme: "light", density: "comfortable", view: undefined, isAddOpen: false });
  });

  it("reads each choice", () => {
    const query = parseQuery("?window=settings&scenario=low-space&theme=dark&density=compact&view=state:waiting&add=1");

    expect(query).toEqual({ window: "settings", scenario: "low-space", theme: "dark", density: "compact", view: "state:waiting", isAddOpen: true });
  });

  it("names the choices when a scenario is unknown", () => {
    expect(() => parseQuery("?scenario=nope")).toThrow(/\?scenario=nope is not one of all, empty/);
  });
});

describe("seedStorage", () => {
  it("replaces what was stored with the chosen theme, density, and view", () => {
    const stored = new Map([["old", "1"]]);
    const storage = { clear: () => stored.clear(), setItem: (key: string, value: string) => void stored.set(key, value) };

    seedStorage(storage, parseQuery("?theme=dark&view=queue:q-work"));

    expect([...stored.keys()]).toEqual(["client-settings", "sidebar-view"]);
    expect(JSON.parse(stored.get("client-settings") ?? "")).toEqual({ theme: "dark", density: "comfortable" });
  });
});

describe("previewHref", () => {
  it("keeps the scenario and look when linking to another window", () => {
    expect(previewHref(parseQuery("?scenario=empty&theme=dark"), "settings")).toBe("?window=settings&scenario=empty&theme=dark&density=comfortable");
  });
});
