import { describe, expect, it } from "vitest";

import { isUndoKey, type UndoKeyInput } from "./undoKey";

const key = (changes: Partial<UndoKeyInput>): UndoKeyInput => ({ key: "z", metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, target: null, ...changes });

describe("isUndoKey", () => {
  it("is ⌘Z on macOS and Ctrl+Z elsewhere", () => {
    expect(isUndoKey(key({ metaKey: true }), true)).toBe(true);
    expect(isUndoKey(key({ ctrlKey: true }), false)).toBe(true);
    expect(isUndoKey(key({ ctrlKey: true }), true)).toBe(false);
  });

  it("leaves redo and plain z alone", () => {
    expect(isUndoKey(key({ metaKey: true, shiftKey: true }), true)).toBe(false);
    expect(isUndoKey(key({}), true)).toBe(false);
  });

  it("leaves undo in a text field to the field", () => {
    const field = { tagName: "INPUT" } as unknown as EventTarget;

    expect(isUndoKey(key({ metaKey: true, target: field }), true)).toBe(false);
  });
});
