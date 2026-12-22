import { describe, expect, it } from "vitest";

import { isComposingKey } from "./composition";

describe("a key of an input method", () => {
  it("is one that the event says is composing", () => {
    expect(isComposingKey(new KeyboardEvent("keydown", { key: "Enter", isComposing: true }))).toBe(true);
  });

  it("is one with key code 229 after the composition has ended, as Safari delivers the committing Enter", () => {
    expect(isComposingKey(new KeyboardEvent("keydown", { key: "Enter", isComposing: false, keyCode: 229 }))).toBe(true);
  });

  it("is not an ordinary Enter", () => {
    expect(isComposingKey(new KeyboardEvent("keydown", { key: "Enter", keyCode: 13 }))).toBe(false);
  });
});
