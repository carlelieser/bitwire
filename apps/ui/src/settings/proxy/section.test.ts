import { describe, expect, it } from "vitest";

import { parseSection, search, sectionsFor } from "../catalog";
import { proxiesSection } from "./section";

describe("the Proxies section's catalogue entry", () => {
  it("names Mode, Type, Host, Port, Resolve DNS through proxy, and Bypass, in the order of the rows", () => {
    const section = proxiesSection();

    expect(section.id).toBe("proxies");
    expect(section.label).toBe("Proxies");
    expect(section.settings).toEqual({ mode: "Mode", type: "Type", host: "Host", port: "Port", remoteDns: "Resolve DNS through proxy", bypass: "Bypass" });
  });

  it("is in every system's list, after Limits", () => {
    for (const platform of ["MacIntel", "Win32", "Linux x86_64"]) {
      const ids = sectionsFor(platform).map((section) => section.id);
      expect(ids.indexOf("proxies")).toBe(ids.indexOf("limits") + 1);
    }
  });

  it("is found by its own name, which shows all of it, and by any one of its settings", () => {
    const sections = sectionsFor("MacIntel");

    expect(search(sections, "proxies").map((section) => [section.id, Object.keys(section.settings).length])).toEqual([["proxies", 6]]);
    expect(search(sections, "bypass").map((section) => [section.id, Object.keys(section.settings)])).toEqual([["proxies", ["bypass"]]]);
    expect(search(sections, "resolve dns").map((section) => [section.id, Object.keys(section.settings)])).toEqual([["proxies", ["remoteDns"]]]);
  });

  it("is found by searching proxy, through its name and through Resolve DNS through proxy, with no keyword of its own", () => {
    const found = search(sectionsFor("MacIntel"), "proxy");

    expect(found.map((section) => [section.id, Object.keys(section.settings).length])).toEqual([["proxies", 6]]);
    expect(search(sectionsFor("MacIntel"), "PROXY").map((section) => section.id)).toEqual(["proxies"]);
    expect(Object.keys(proxiesSection())).toEqual(["id", "label", "settings"]);
  });

  it("names every section ?section= can open, those the string catalogue builds included", () => {
    for (const section of sectionsFor("MacIntel", true, true)) {
      expect(parseSection(section.id)).toBe(section.id);
    }
  });

  it("is a section a window can be opened on", () => {
    expect(parseSection("proxies")).toBe("proxies");
    expect(parseSection("limits")).toBe("limits");
    expect(parseSection("nowhere")).toBeUndefined();
    expect(parseSection(null)).toBeUndefined();
  });
});
