// A plugin's words are shown as text, cleaned and cut (PLUGINS §7.5).

import { describe, expect, it } from "vitest";

import { bounded, shownText } from "./text";

describe("shownText", () => {
  it("leaves out invisible formatting, controls, and separators", () => {
    expect(shownText("Bit\u200Bwire\u202E \u0007ok\u2028", "label")).toBe("Bitwire ok");
  });

  it("keeps line feeds in prose and turns separators into them", () => {
    expect(shownText("one\u2028two\r\nthree", "prose")).toBe("one\ntwo\n\nthree");
  });

  it("marks a text cut before it was scanned even when cleaning shortened it", () => {
    const text = `${"\u200B".repeat(400)}tail`;
    expect(shownText(text, "label")).toBe("…");
  });
});

describe("bounded", () => {
  it("counts code points, so a cut never splits one", () => {
    expect(bounded("\u{1F600}\u{1F600}\u{1F600}", 2)).toBe("\u{1F600}…");
  });
});
