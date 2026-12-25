import { describe, expect, it } from "vitest";

import { parseQuery, previewHref, seedStorage } from "./query";

describe("parseQuery", () => {
  it("defaults to the full scenario in light theme with no window", () => {
    expect(parseQuery("")).toEqual({ window: undefined, scenario: "all", theme: "light", density: "comfortable", view: undefined, isAddOpen: false, isSkippingAdd: false, text: "", refused: [], empty: [], elsewhere: [], notUnicode: [], isPickNotUnicode: false, locale: "en-US" });
  });

  it("reads the counts of starts' files that aren't valid text, and picks that give such a path", () => {
    const query = parseQuery("?not-unicode=1&not-unicode=2&not-unicode=nope&pick=not-unicode");

    expect([query.notUnicode, query.isPickNotUnicode]).toEqual([[1, 2], true]);
  });

  it("reads each choice", () => {
    const query = parseQuery("?window=settings&scenario=low-space&theme=dark&density=compact&view=state:waiting&add=1&locale=ar-XB");

    expect(query).toEqual({ window: "settings", scenario: "low-space", theme: "dark", density: "compact", view: "state:waiting", isAddOpen: true, isSkippingAdd: false, text: "", refused: [], empty: [], elsewhere: [], notUnicode: [], isPickNotUnicode: false, locale: "ar-XB" });
  });

  it("names the choices when a scenario is unknown", () => {
    expect(() => parseQuery("?scenario=nope")).toThrow(/\?scenario=nope is not one of all, empty/);
  });

  it("names the locales this build carries when one is unknown", () => {
    expect(() => parseQuery("?locale=fr-FR")).toThrow("Preview: ?locale=fr-FR is not one of en-US, en-XA, ar-XB");
  });
});

describe("parseQuery add window", () => {
  it("starts the standalone add window with the text in the address", () => {
    const query = parseQuery("?window=add&text=https%3A%2F%2Fa.example%2Fx.iso");

    expect(query.window).toBe("add");
    expect(query.text).toBe("https://a.example/x.iso");
  });

  it("can start with the add dialog skipped", () => {
    expect(parseQuery("?skip=1").isSkippingAdd).toBe(true);
    expect(parseQuery("").isSkippingAdd).toBe(false);
  });
});

describe("seedStorage", () => {
  it("replaces what was stored with the chosen theme, density, and view", () => {
    const stored = new Map([["old", "1"]]);
    const storage = { clear: () => stored.clear(), setItem: (key: string, value: string) => void stored.set(key, value) };

    seedStorage(storage, parseQuery("?theme=dark&view=queue:q-work"));

    expect([...stored.keys()]).toEqual(["client-settings", "sidebar-view"]);
    expect(JSON.parse(stored.get("client-settings") ?? "")).toEqual({ theme: "dark", density: "comfortable", skipAddDialog: false });
  });
});

describe("previewHref", () => {
  it("keeps the scenario and look when linking to another window", () => {
    expect(previewHref(parseQuery("?scenario=empty&theme=dark&locale=en-XA"), "settings")).toBe("?window=settings&scenario=empty&theme=dark&density=comfortable&locale=en-XA");
  });
});
