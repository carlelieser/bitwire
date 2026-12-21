import { describe, expect, it } from "vitest";

import { addsOnKey } from "./submitKey";

const press = (tagName: string, isModified = false, key = "Enter") => addsOnKey({ key, isModified, target: { tagName } });

describe("adding from the keyboard", () => {
  it("adds on Enter in a field that takes one line", () => {
    expect(press("INPUT")).toBe(true);
  });

  it("leaves Enter to a button, so Change folder and Choose can be pressed", () => {
    expect(press("BUTTON")).toBe(false);
  });

  it("leaves Enter in the links box as a new line, and adds with the modifier", () => {
    expect(press("TEXTAREA")).toBe(false);
    expect(press("TEXTAREA", true)).toBe(true);
  });

  it("adds with the modifier from a button too, and ignores other keys", () => {
    expect(press("BUTTON", true)).toBe(true);
    expect(press("INPUT", false, " ")).toBe(false);
  });
});
