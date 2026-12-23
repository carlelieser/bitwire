// The rule for invisible characters runs the cases the engine runs
// (api/plugin-ui-cases.json, "invisible"), in shown text and in file names.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import tables from "../../../../api/text-joiners.json";
import { sanitizeName } from "../category/filename";
import { shownText } from "../plugins/text";
import { isInvisible, isKept, keep } from "./invisible";

const { cases } = sharedCases.invisible;

describe("the rule for invisible characters", () => {
  it("has the shared cases", () => {
    expect(cases.length).toBeGreaterThanOrEqual(20);
  });

  it.each(cases)("$about", ({ raw, kept }) => {
    expect(keep(raw)).toBe(kept);
    expect(shownText(raw, "label")).toBe(kept);
    expect(sanitizeName(raw)).toBe(kept);
  });

  it("removes controls, formats, separators, and lone surrogates outside a joining context", () => {
    for (const invisible of ["\u0000", "\t", "\u0085", "\u00ad", "\u200d", "\u2028", "\u2029", "\u{E007F}", "\uD800"]) {
      expect(isInvisible(invisible)).toBe(true);
    }
    for (const visible of ["a", " ", "\u00a0", "\u094d", "\ufe0f", "\u{1F3F4}"]) {
      expect(isInvisible(visible)).toBe(false);
    }
  });

  it("judges each character in its context", () => {
    const points = [..."\u{1F469}\u200d\u{1F4BB}a\u200db"];
    expect(points.map((_point, index) => isKept(points, index))).toEqual([true, true, true, true, false, true]);
  });

  it("judges a joiner on the text as given", () => {
    expect(keep("\u0915\u094d\u200b\u200d")).toBe("\u0915\u094d");
    expect(keep("\u0628\u064b\u200c\u064b\u0628")).toBe("\u0628\u064b\u200c\u064b\u0628");
    expect(keep("\u2764\ufe0f\u200c\u200d\u{1F525}")).toBe("\u2764\ufe0f\u200d\u{1F525}");
  });

  it("leaves out a joiner a cut parted from what it joins", () => {
    expect(shownText(`${"a".repeat(77)}\u{1F469}\u200d\u{1F4BB}x`, "label")).toBe(`${"a".repeat(77)}\u{1F469}…`);
    expect(sanitizeName(`${"a".repeat(248)}\u{1F469}\u200d\u{1F4BB}`)).toBe(`${"a".repeat(248)}\u{1F469}`);
  });

  it("keeps line feeds in prose while it judges each line", () => {
    expect(shownText("\u{1F469}\u200d\u{1F4BB}\n\u200d\u{1F4BB}", "prose")).toBe("\u{1F469}\u200d\u{1F4BB}\n\u{1F4BB}");
  });

  it.each(Object.entries(tables).filter(([key]) => key !== "about"))("reads the %s table in order", (_key, ranges) => {
    const flat = (ranges as number[][]).flat();
    expect(flat).toEqual([...flat].sort((first, second) => first - second));
  });
});
