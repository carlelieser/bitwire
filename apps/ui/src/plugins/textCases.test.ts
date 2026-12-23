// A label is cleaned and cut as the cases shared with the desktop shell say
// (api/plugin-ui-cases.json, "texts"), which cleans the tray's labels again.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { shownText } from "./text";

const { unshown, labels } = sharedCases.texts;

/** Every code point is checked, a plane of 65,536 to a test. */
const PLANE = 0x10000;
const PLANES = Array.from({ length: 17 }, (_, plane) => plane);

const isListed = (code: number) => unshown.some(([first, last]) => code >= (first ?? 0) && code <= (last ?? 0));
const isSurrogate = (code: number) => code >= 0xd800 && code <= 0xdfff;

describe("shared label cases", () => {
  it.each(labels)("$about", (entry) => {
    expect(shownText(entry.raw, "label")).toBe(entry.shown);
  });

  it.each(PLANES)("leaves out exactly the characters the cases list, and keeps every other, in plane %i", (plane) => {
    const wrong: string[] = [];
    for (let code = plane * PLANE; code < (plane + 1) * PLANE; code += 1) {
      if (isSurrogate(code) || code > 0x10ffff) {
        continue;
      }
      const kept = shownText(`a${String.fromCodePoint(code)}b`, "label") === `a${String.fromCodePoint(code)}b`;
      if (kept === isListed(code)) {
        wrong.push(code.toString(16));
      }
    }
    expect(wrong).toEqual([]);
  });
});
