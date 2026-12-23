// A label is cleaned and cut as the cases shared with the desktop shell say
// (api/plugin-ui-cases.json, "texts"), which cleans the tray's labels again.

import { describe, expect, it } from "vitest";

import sharedCases from "../../../../api/plugin-ui-cases.json";
import { shownText } from "./text";

const { unshown, labels } = sharedCases.texts;

const isListed = (code: number) => unshown.some(([first, last]) => code >= (first ?? 0) && code <= (last ?? 0));
const isSurrogate = (code: number) => code >= 0xd800 && code <= 0xdfff;

describe("shared label cases", () => {
  it.each(labels)("$about", (entry) => {
    expect(shownText(entry.raw, "label")).toBe(entry.shown);
  });

  it("leaves out exactly the characters the cases list, and keeps every other", () => {
    const wrong: string[] = [];
    for (let code = 0; code <= 0x10ffff; code += 1) {
      if (isSurrogate(code)) {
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
