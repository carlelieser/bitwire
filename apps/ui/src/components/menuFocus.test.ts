import { describe, expect, it } from "vitest";

import { initialFocus } from "./menuFocus";

const groups = [[{ id: "pause", isDisabled: true }, { id: "copy" }], [{ id: "edit" }]];

describe("initialFocus", () => {
  it("picks the first enabled item when the keyboard opened the menu", () => {
    expect(initialFocus({ isKeyboard: true }, groups)).toBe("copy");
  });

  it("looks past a group whose items are all disabled", () => {
    expect(initialFocus({ isKeyboard: true }, [[{ id: "a", isDisabled: true }], [{ id: "b" }]])).toBe("b");
  });

  it("leaves focus on the menu when a pointer opened it", () => {
    expect(initialFocus({}, groups)).toBeUndefined();
    expect(initialFocus(null, groups)).toBeUndefined();
  });

  it("has nothing to focus when every item is disabled", () => {
    expect(initialFocus({ isKeyboard: true }, [[{ id: "a", isDisabled: true }]])).toBeUndefined();
  });
});
